//! A different model size requires new NGX handles. Keep evaluating the
//! current chain while the new handles are created, one per present. Never
//! sample an old picture or block the CPU waiting for a GPU fence.
use super::*;

pub(super) struct Pending {
    made: Made,
    features: Vec<Feature>,
}

fn work_bytes(work: [u32; 2], passes: u32) -> u64 {
    pixels(work).saturating_mul(if passes > 1 { 12 } else { 8 })
}

// The old chain is already charged to DXGI. Count only what remains to
// allocate. A short overlap can borrow part of the streaming margin while
// the old chain retires. Preserve the FG reserve and 128 MiB at all times.
fn fits(memory: Option<Figures>, work: [u32; 2], passes: u32, built: u32) -> bool {
    memory.is_some_and(|f| {
        let extra = feature_bytes(work)
            .saturating_mul(u64::from(passes.saturating_sub(built)))
            .saturating_add(work_bytes(work, passes));
        let fg = f.base_target().saturating_sub(f.target());
        let ceiling = f.budget.saturating_sub(fg).saturating_sub(128 << 20);
        ceiling.saturating_sub(f.used) >= extra
    })
}

#[derive(Debug, PartialEq)]
enum Next {
    Wait,
    Create,
    Swap,
    RetireFirst,
}

fn next(finished: u64, last: u64, built: u32, passes: u32, room: bool) -> Next {
    if last > finished {
        Next::Wait
    } else if !room {
        Next::RetireFirst
    } else if built < passes {
        Next::Create
    } else {
        Next::Swap
    }
}

impl State {
    pub(super) fn cancel_resize(&mut self) {
        if let Some(pending) = self.resize.take() {
            self.retire(Box::new(pending));
        }
    }

    pub(super) fn submit_feature(
        &mut self,
        host: &Host,
        mut inner: runtime::Feature,
    ) -> (Feature, bool, u32) {
        let mut result = 0;
        let ran = self.run(host, |list| result = inner.create(list));
        // Even a rejected creation may have recorded commands. Callers
        // retire its handle and parameter map behind this fence.
        let feature = Feature {
            inner: Arc::new(inner),
            made_at: self.sent,
            fresh: true,
        };
        (feature, ran, result)
    }

    pub(super) fn resize_for_frame(
        &mut self,
        host: &Host,
        requested: Made,
        cfg: (u32, u32),
        tuning: &Tuning,
    ) -> Made {
        let Some(active) = self.made_for else {
            return requested;
        };
        let passes = self.features.len() as u32;
        if active == requested
            || active.size != requested.size
            || active.picture != requested.picture
            || !adaptive::needs_card_clock()
            || self.rendered_scale == 0.0
            || self.feature_cfg_for != Some(cfg)
            || passes == 0
            || self.features_target != Some(passes)
            || self.session.is_none()
            || self.textures.is_none()
        {
            self.cancel_resize();
            return requested;
        }
        if self.resize.as_ref().is_some_and(|r| r.made != requested) {
            self.cancel_resize();
        }
        let mut pending = self.resize.take().unwrap_or_else(|| Pending {
            made: requested,
            features: Vec::with_capacity(passes as usize),
        });
        let built = pending.features.len() as u32;
        let last = pending.features.last().map_or(0, |f| f.made_at);
        let work = requested.work;
        let finished = self.reap();
        let memory = (last <= finished).then(fresh_figures).flatten();
        let room = fits(memory, work, passes, built);
        if last <= finished && !room {
            tracing::info!(
                built,
                passes,
                free_mib = memory.map(|f| f.budget.saturating_sub(f.used) >> 20),
                pass_mib = feature_bytes(work) >> 20,
                "Adaptive NR: overlap budget"
            );
        }
        let fallback = |s: &mut State, pending: Pending, why: &str| {
            if !pending.features.is_empty() {
                s.retire(Box::new(pending));
            }
            if adaptive::defer_raise(s.rendered_scale, s.resolution.applied) {
                s.resolution = Resolution::new(s.rendered_scale);
                tracing::info!(
                    ?work,
                    why,
                    "Adaptive NR: keeping current size and deferring increase"
                );
                return active;
            }
            tracing::info!(?work, why, "Adaptive NR: retiring old size before resize");
            requested
        };
        match next(finished, last, built, passes, room) {
            Next::Wait => {}
            Next::RetireFirst => return fallback(self, pending, "limited GPU memory"),
            Next::Create => {
                let inner = runtime::Feature::prepare(self.session.as_ref().unwrap(), |map| {
                    configure_creation(map, work, tuning)
                });
                let Ok(inner) = inner else {
                    return fallback(self, pending, "feature preparation failed");
                };
                let (feature, ran, result) = self.submit_feature(host, inner);
                let ok = ran && succeeded(result) && feature.inner.created();
                pending.features.push(feature);
                if !ok {
                    return fallback(self, pending, "parallel creation rejected");
                }
            }
            Next::Swap => {
                // The full-size resolve and its format are unchanged. Keep its
                // stable address and allocate only the model-sized surfaces.
                let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
                let allocate = |rest| texture(host, work, PROXY_FORMAT, uav, rest);
                let textures = (|| -> Result<Textures, String> {
                    Ok(Textures {
                        proxy: allocate(PROXY_REST)?,
                        model: allocate(OUTPUT_REST)?,
                        ping: (passes > 1).then(|| allocate(OUTPUT_REST)).transpose()?,
                        resolved: self.textures.as_ref().unwrap().resolved.clone(),
                    })
                })();
                let Ok(textures) = textures else {
                    return fallback(self, pending, "work texture allocation failed");
                };
                let previous = std::mem::replace(&mut self.features, pending.features);
                let old = self.textures.replace(textures);
                self.retire(Box::new((previous, old)));
                self.made_for = Some(requested);
                // Each new feature is fresh and resets its own temporal history.
                tracing::info!(from = ?active.work, to = ?work, passes, "Adaptive NR: switched prepared features");
                return requested;
            }
        }
        self.resize = Some(pending);
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_switch_after_the_whole_chain_is_ready() {
        assert_eq!(next(3, 0, 0, 2, true), Next::Create);
        assert_eq!(next(3, 4, 1, 2, false), Next::Wait);
        assert_eq!(next(5, 4, 1, 2, true), Next::Create);
        assert_eq!(next(5, 6, 2, 2, true), Next::Wait);
        assert_eq!(next(6, 6, 2, 2, true), Next::Swap);
        assert_eq!(next(6, 6, 2, 2, false), Next::RetireFirst);
    }

    #[test]
    fn staging_reserves_all_remaining_passes_and_just_one_ping() {
        let work = [1920, 1080];
        let budget = 10 << 30;
        let free = |space| {
            Some(Figures {
                budget,
                system: budget,
                used: budget - (128 << 20) - space,
            })
        };
        let pass = feature_bytes(work);
        let textures = pixels(work) * 12;
        assert!(!fits(None, work, 2, 0));
        assert!(!fits(free(pass + textures), work, 2, 0));
        assert!(fits(free(pass + textures), work, 2, 1));
        assert!(fits(free(2 * pass + textures), work, 2, 0));
        assert!(fits(free(textures), work, 3, 3));
        assert!(!fits(free(textures - 1), work, 3, 3));
    }
}
