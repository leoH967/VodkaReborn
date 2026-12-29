//! An optional per-panel snapshot. Both presenters submit to the same ordered
//! graphics queue. A list writes, samples and restores each texture together,
//! so it can be reused even if another list gets submitted first or cancelled.

use super::{Fit, Layer, Pass, View};
use crate::host::transition;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

struct Surface<'a> {
    texture: ID3D12Resource,
    view: View<'a>,
}

pub(in crate::overlay) struct Backdrop<'a> {
    source: Surface<'a>,
    small: Surface<'a>,
    rtv: ID3D12DescriptorHeap,
    size: (u32, u32),
    reduced: (u32, u32),
    format: DXGI_FORMAT,
    reduce: ID3D12PipelineState,
    composite: ID3D12PipelineState,
}

const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
const TARGET: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_RENDER_TARGET;
const SOURCE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;
const DEST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;

fn footprint((w, h): (u32, u32), format: DXGI_FORMAT) -> Option<(u32, u32)> {
    if !(4..=16384).contains(&w) || !(4..=16384).contains(&h) {
        return None;
    }
    let bytes = match format {
        DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R10G10B10A2_UNORM => 4,
        _ => return None,
    };
    let reduced = (w.div_ceil(4), h.div_ceil(4));
    // Avoid a very large temporary allocation on oversized or multi-monitor
    // outputs. Above this point the standard alpha blend remains available.
    let pixels = u64::from(w * h + reduced.0 * reduced.1);
    (pixels * bytes <= 64 * 1024 * 1024).then_some(reduced)
}

impl<'a> Backdrop<'a> {
    pub fn new(pass: &'a Pass, device: &ID3D12Device, size: (u32, u32), format: DXGI_FORMAT) -> Option<Self> {
        let reduced = footprint(size, format)?;
        let reduce = pass.pipeline(device, format, Layer::Reduce)?;
        let composite = pass.pipeline(device, format, Layer::Glass)?;
        let surface = |(width, height): (u32, u32), flags| -> Option<Surface<'a>> {
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(width), Height: height, DepthOrArraySize: 1, MipLevels: 1,
                Format: format, Flags: flags, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let mut texture = None;
            // SAFETY: single-plane typed surfaces, both at rest in READ.
            unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, READ, None, &mut texture).ok()? };
            let texture = texture?;
            // The standalone WARP fixture has no global host. Looking one up
            // in the memory tracker would attempt to initialise another device.
            #[cfg(not(test))]
            crate::hostmem::committed(crate::hostmem::Pool::Textures, &heap, &texture);
            let view = pass.view(device, &texture)?;
            Some(Surface { texture, view })
        };
        let source = surface(size, D3D12_RESOURCE_FLAG_NONE)?;
        let small = surface(reduced, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET)?;
        // SAFETY: only the reduced surface can be bound here. The descriptor
        // is immutable and owned by this snapshot, including during retirement.
        let rtv = unsafe {
            let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default()
            }).ok()?;
            device.CreateRenderTargetView(&small.texture, None, heap.GetCPUDescriptorHandleForHeapStart());
            heap
        };
        Some(Self { source, small, rtv, size, reduced, format, reduce, composite })
    }

    pub fn draw(&self, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, target: D3D12_CPU_DESCRIPTOR_HANDLE,
                panel: &View<'_>, fit: Fit, corner: u32, white: f32) {
        let region = D3D12_BOX {
            left: fit.x, top: fit.y, front: 0,
            right: fit.x + self.size.0, bottom: fit.y + self.size.1, back: 1,
        };
        let location = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: borrowed pointer. Back lives through present and Batch
            // owns this snapshot until retirement.
            pResource: unsafe { std::mem::transmute_copy(resource) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY: prepare checked the region fits the current output. The two
        // textures exactly match the swap chain format and are not multisampled.
        let small_target = unsafe {
            list.ResourceBarrier(&[transition(back, TARGET, SOURCE), transition(&self.source.texture, READ, DEST)]);
            list.CopyTextureRegion(&location(&self.source.texture), 0, 0, 0, &location(back), Some(&region));
            list.ResourceBarrier(&[
                transition(back, SOURCE, TARGET), transition(&self.source.texture, DEST, READ),
                transition(&self.small.texture, READ, TARGET),
            ]);
            self.rtv.GetCPUDescriptorHandleForHeapStart()
        };
        let pass = self.source.view.pass;
        pass.begin(list, small_target, &self.reduce);
        self.source.view.draw(list, Fit { x: 0, y: 0, ..fit }, self.reduced, self.format, 0.0, None);
        // SAFETY: the next draw samples the reduced surface in its rest state.
        unsafe { list.ResourceBarrier(&[transition(&self.small.texture, TARGET, READ)]) };
        pass.begin(list, target, &self.composite);
        panel.draw(list, fit, self.size, self.format, white, Some((&self.small.view, corner)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_is_bounded_and_preserves_odd_pixel_extents() {
        let sdr = DXGI_FORMAT_R8G8B8A8_UNORM;
        assert_eq!(footprint((351, 225), sdr), Some((88, 57)));
        assert_eq!(footprint((2500, 1532), DXGI_FORMAT_R16G16B16A16_FLOAT), Some((625, 383)));
        assert_eq!(footprint((3840, 2160), DXGI_FORMAT_R16G16B16A16_FLOAT), None);
        assert_eq!(footprint((3840, 2160), DXGI_FORMAT_UNKNOWN), None);
        assert_eq!(footprint((0, 80), sdr), None);
        assert_eq!(footprint((u32::MAX, u32::MAX), sdr), None);
    }
}
