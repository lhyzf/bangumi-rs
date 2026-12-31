//! The rendering-backend settings' pure model (设置-动画「硬件加速」/
//! 「渲染 GPU」): hardware identifiers of a selectable adapter, the saved
//! choice and the rules that match one to a fresh listing. Ported from Argus
//! `crates/argus-app/src/settings/graphics.rs` — the `Settings`
//! fields that carry these live in [`crate::prefs`]; the host side that maps
//! them onto the renderer is `src-gpui/src/graphics.rs` (Argus
//! `src-gpui/src/settings.rs`).

use serde::{Deserialize, Serialize};

/// Hardware identifiers and display name of a selectable graphics adapter
/// (Argus `SelectedAdapter`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedAdapter {
    pub vendor_id: u32,
    pub device_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_sys_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pci: Option<(u32, u32, u32)>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

impl SelectedAdapter {
    /// Finds the matching adapter among `candidates`: exact PCI address and
    /// device IDs first, then unique device IDs when moved to another slot
    /// (Argus `SelectedAdapter::select`).
    pub fn select(&self, candidates: &[Self]) -> Option<usize> {
        if let Some(pci) = self.pci {
            if let Some(sub_sys_id) = self.sub_sys_id
                && let Some(index) = candidates.iter().position(|c| {
                    c.vendor_id == self.vendor_id
                        && c.device_id == self.device_id
                        && c.sub_sys_id == Some(sub_sys_id)
                        && c.pci == Some(pci)
                })
            {
                return Some(index);
            }
            if let Some(index) = candidates.iter().position(|c| {
                c.vendor_id == self.vendor_id && c.device_id == self.device_id && c.pci == Some(pci)
            }) {
                return Some(index);
            }
        }
        if let Some(sub_sys_id) = self.sub_sys_id {
            let mut matches = candidates.iter().enumerate().filter(|(_, c)| {
                c.vendor_id == self.vendor_id
                    && c.device_id == self.device_id
                    && c.sub_sys_id == Some(sub_sys_id)
            });
            if let Some((index, _)) = matches.next()
                && matches.next().is_none()
            {
                return Some(index);
            }
        }
        let mut matches = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.vendor_id == self.vendor_id && c.device_id == self.device_id);
        let (index, _) = matches.next()?;
        matches.next().is_none().then_some(index)
    }
}

/// 1-based ordinal for each adapter whose `name` appears more than once among
/// `adapters`, or `None` when its `name` is unique (Argus `adapter_ordinals`).
pub fn adapter_ordinals(adapters: &[SelectedAdapter]) -> Vec<Option<usize>> {
    let mut totals = std::collections::HashMap::<&str, usize>::new();
    for adapter in adapters {
        *totals.entry(adapter.name.as_str()).or_insert(0) += 1;
    }
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    adapters
        .iter()
        .map(|adapter| {
            if totals.get(adapter.name.as_str()).copied().unwrap_or(0) > 1 {
                let next = seen.entry(adapter.name.as_str()).or_insert(0);
                *next += 1;
                Some(*next)
            } else {
                None
            }
        })
        .collect()
}

/// Which graphics adapter draws the interface while hardware acceleration is
/// on (Argus `GraphicsAdapter`): `Auto` follows the system's adapter order,
/// `Adapter` pins one card.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GraphicsAdapter {
    /// Follow the system's adapter order (including Windows Graphics Settings).
    #[default]
    Auto,
    /// A specific hardware adapter.
    Adapter(SelectedAdapter),
}

impl Serialize for GraphicsAdapter {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            GraphicsAdapter::Auto => serializer.serialize_str("auto"),
            GraphicsAdapter::Adapter(adapter) => adapter.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for GraphicsAdapter {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match serde_json::Value::deserialize(d)? {
            serde_json::Value::String(text) if text == "auto" => Ok(GraphicsAdapter::Auto),
            value @ serde_json::Value::Object(_) => {
                let adapter: SelectedAdapter =
                    serde_json::from_value(value).map_err(serde::de::Error::custom)?;
                if adapter.vendor_id == 0 && adapter.device_id == 0 {
                    return Err(serde::de::Error::custom("missing adapter device IDs"));
                }
                Ok(GraphicsAdapter::Adapter(adapter))
            }
            _ => Err(serde::de::Error::custom("unknown graphics adapter")),
        }
    }
}

/// The adapter name shown in the rendering GPU list, clipped to one line
/// (Argus `settings/animation.rs::clipped_gpu`: 56 chars, ellipsis after).
pub fn clip_adapter_name(name: &str) -> String {
    const MAX: usize = 56;
    if name.chars().count() <= MAX {
        name.to_owned()
    } else {
        name.chars().take(MAX - 1).chain(Some('…')).collect()
    }
}

/// Whether the 渲染 GPU row earns its place: with fewer than two hardware
/// adapters the only meaningful choice is 自动, so the row stays hidden
/// (a single card adds no choice of its own; an empty listing is what
/// platforms without adapter routing report).
pub fn shows_adapter_choice(adapters: usize) -> bool {
    adapters >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(vendor_id: u32, device_id: u32, bus: u32, name: &str) -> SelectedAdapter {
        SelectedAdapter {
            vendor_id,
            device_id,
            sub_sys_id: None,
            pci: Some((bus, 0, 0)),
            name: name.to_owned(),
        }
    }

    /// Same-name cards get 1-based ordinals in listing order; unique names
    /// get none (Argus `adapter_ordinals` semantics).
    #[test]
    fn same_name_adapters_are_numbered_in_order() {
        let listed = vec![
            adapter(0x10de, 0x1234, 1, "Contoso Card"),
            adapter(0x10de, 0x5678, 2, "Contoso Card"),
            adapter(0x1002, 0x9abc, 3, "Contoso iGPU"),
        ];
        assert_eq!(adapter_ordinals(&listed), vec![Some(1), Some(2), None]);
        assert!(adapter_ordinals(&[]).is_empty());
    }

    /// A saved card matches the listing by PCI address first, then by the
    /// unique device ID after a slot move, and misses entirely when gone.
    #[test]
    fn a_saved_adapter_selects_by_pci_then_device_id() {
        let listed = vec![
            adapter(0x10de, 0x1234, 1, "Contoso Card"),
            adapter(0x10de, 0x1234, 2, "Contoso Card"),
        ];
        // Exact PCI match wins even among same device IDs.
        let saved = adapter(0x10de, 0x1234, 2, "Contoso Card");
        assert_eq!(saved.select(&listed), Some(1));

        // Moved to another slot: the unique device ID still finds it.
        let docked = vec![adapter(0x10de, 0x1234, 7, "Contoso Card")];
        assert_eq!(saved.select(&docked), Some(0));

        // Gone from the listing: no match (shown as unavailable).
        let gone = vec![adapter(0x1002, 0x9abc, 1, "Contoso iGPU")];
        assert_eq!(saved.select(&gone), None);

        // Ambiguous device IDs without a PCI address do not guess.
        let twins = vec![
            SelectedAdapter {
                pci: None,
                ..listed[0].clone()
            },
            SelectedAdapter {
                pci: None,
                ..listed[1].clone()
            },
        ];
        let blind = SelectedAdapter { pci: None, ..saved };
        assert_eq!(blind.select(&twins), None);
    }

    /// `Auto` serializes as the string `"auto"`, a pinned card as its
    /// identifiers; anything else is refused (Argus `GraphicsAdapter`).
    #[test]
    fn the_choice_round_trips_and_refuses_junk() {
        assert_eq!(
            serde_json::to_string(&GraphicsAdapter::Auto).unwrap(),
            r#""auto""#
        );
        let chosen = GraphicsAdapter::Adapter(SelectedAdapter {
            vendor_id: 0x10de,
            device_id: 0x1234,
            sub_sys_id: Some(0xabcd),
            pci: Some((1, 0, 0)),
            name: "Contoso Card".into(),
        });
        let text = serde_json::to_string(&chosen).unwrap();
        assert_eq!(
            serde_json::from_str::<GraphicsAdapter>(&text).unwrap(),
            chosen
        );
        assert_eq!(
            serde_json::from_str::<GraphicsAdapter>(r#""auto""#).unwrap(),
            GraphicsAdapter::Auto
        );
        // A zeroed object is a broken record, not a card.
        assert!(serde_json::from_str::<GraphicsAdapter>(r#"{}"#).is_err());
        assert!(serde_json::from_str::<GraphicsAdapter>(r#"42"#).is_err());
    }

    /// Long names clip to 56 characters with an ellipsis (Argus
    /// `clipped_gpu`); short ones stay verbatim.
    #[test]
    fn long_adapter_names_clip_to_one_line() {
        assert_eq!(clip_adapter_name("Contoso Card"), "Contoso Card");
        let long: String = "N".repeat(80);
        let clipped = clip_adapter_name(&long);
        assert_eq!(clipped.chars().count(), 56);
        assert!(clipped.ends_with('…'));
    }

    /// The row only shows where there is a real choice beyond 自动: no
    /// listing / one card hide it, two or more show it.
    #[test]
    fn the_gpu_row_needs_at_least_two_adapters() {
        assert!(!shows_adapter_choice(0));
        assert!(!shows_adapter_choice(1));
        assert!(shows_adapter_choice(2));
        assert!(shows_adapter_choice(4));
    }
}
