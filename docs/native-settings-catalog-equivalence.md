# Native settings catalog compatibility review

The original catalog was exported from Native source commit 9afa82467e806088e21e421717e21dff2c267bbc (tree 0f5a9537c07a05100e47c2d98a5e72bbd76b21d5) for host d9b5fa98c57bb30e616b1933ffbb102342eab8fe31854e9b9af721d1e6355a45.

The 49 Git blobs in the complete settings crate and deterministic native_title_aggregate_catalog exporter in the published v1.2.2 and v1.2.4 corresponding source archives match the original source byte-for-byte. This includes the knob definitions, profile tables, defaults, settings serialization, and export implementation. The exporter consumes the settings crate's KNOBS and Profile data and emits the same reviewed 81 knobs, 24 preset members and four console profiles. Catalog and metadata validation are unchanged.

Verified Native runtime host triples:
- v1.2.2 and earlier managed 64C4: commit 64b53a15a6392dd96647462e36df0f42a77ac287; tree 4c462e01065ed0254e10acbe42d20b5178ce9e78; host SHA256 64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd.
- v1.2.3/v1.2.4 E5D2: commit ebb480437154af57d11ab709cf7ec220810f25f3; tree 714cd22a448583036b651d1c7fd59f74fd04f1fc; host SHA256 e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8.

Both normal and legacy-stock packages contain the same exact host for their release. This is a bounded settings-interface compatibility review only. It does not approve arbitrary future hosts, bypass managed package verification, or change the actual renderer/settings values. The current launcher reuses the original independently exported and validated catalog.
