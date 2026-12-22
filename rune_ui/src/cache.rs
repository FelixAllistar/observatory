use super::*;
use std::cell::RefCell;

// El clones share Rune's Rc<Shape>. Keep only the last size/settings for each
// plot and drop all data-dependent entries together on a new selection or load.
#[derive(Default)]
pub struct PlotCache {
    pub curves: Slot<plots::CurveKey, plots::Curves>,
    pub stars: Slot<plots::StarKey, plots::Stars>,
    pub tiles: std::collections::BTreeMap<String, Slot<(String, f32, f32, bool, bool, u32, bool), El>>,
}

pub struct Slot<K, V>(Option<(K, V)>);
impl<K, V> Default for Slot<K, V> {
    fn default() -> Self {
        Self(None)
    }
}
impl<K: PartialEq, V> Slot<K, V> {
    pub fn current(&self) -> Option<&V> {
        self.0.as_ref().map(|p| &p.1)
    }
    pub fn get(&mut self, key: K, build: impl FnOnce() -> V) -> &V {
        if self.0.as_ref().is_none_or(|(old, _)| *old != key) {
            self.0 = Some((key, build()));
        }
        &self.0.as_ref().unwrap().1
    }
}

#[derive(Default)]
pub struct RunIndex {
    pub visible: Vec<usize>,
    pub selected: Vec<usize>,
    pub filters: [Vec<String>; 4],
    pub triggers: [std::cell::OnceCell<El>; 4],
    pub sweeps: bool,
    pub active: usize,
    pub hidden: usize,
    pub drops: u64,
    pub metrics: Vec<String>,
    pub axes: Vec<String>,
    pub plots: RefCell<PlotCache>,
}
impl RunIndex {
    pub fn build(s: &State) -> Self {
        let all = &s.data.runs;
        let mut index = Self::default();
        let mut options: [BTreeSet<&str>; 4] = Default::default();
        let mut keys = BTreeSet::new();
        let mut config = BTreeSet::new();
        for (i, r) in all.iter().enumerate() {
            index.active += usize::from(r["status"] == "running");
            index.hidden += usize::from(s.selection.hidden.contains(id(r)));
            index.drops += r["drops"].as_u64().unwrap_or_default();
            index.sweeps |= group(r) != field(r, "env");
            for (opts, k) in options.iter_mut().zip(FILTERS) {
                opts.insert(attr(r, k));
            }
            keys.extend(metrics(r));
            if let Some(cfg) = r["cfg"].as_object() {
                for name in cfg.keys() {
                    let k = format!("cfg.{name}");
                    if !config.contains(&k) && s.value(r, &k).is_some() {
                        config.insert(k);
                    }
                }
            }
            if s.selection.visible(r) {
                index.visible.push(i);
                if !s.selection.excluded.contains(id(r)) {
                    index.selected.push(i);
                }
            }
        }
        index.filters = options.map(|mut set| {
            set.insert("");
            set.into_iter().map(String::from).collect()
        });
        index.metrics = keys.into_iter().map(String::from).collect();
        let defaults = ["uptime", "steps", "epoch", "score"];
        index.axes.extend(defaults.map(String::from));
        index.axes.extend(
            index
                .metrics
                .iter()
                .filter(|k| !defaults.contains(&k.as_str()))
                .cloned(),
        );
        index.axes.extend(config);
        index
    }
}

#[test]
fn slot_reuses_geometry_until_key_changes() {
    let mut slot = Slot::default();
    assert_eq!(*slot.get(1, || 42), 42);
    assert_eq!(*slot.get(1, || panic!("unexpected rebuild")), 42);
    assert_eq!(*slot.get(2, || 99), 99);
}
