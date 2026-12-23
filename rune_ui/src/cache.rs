use super::*;
use std::cell::RefCell;

// El clones share Rune's Rc<Shape>. Keep only the last size/settings for each
// plot and drop all data-dependent entries together on a new selection or load.
#[derive(Default)]
pub struct PlotCache {
    pub curves: Slot<plots::CurveKey, plots::Curves>,
    pub stars: Slot<plots::StarKey, plots::Stars>,
    pub tiles: std::collections::BTreeMap<String, Slot<(String, f32, f32, bool, bool, u32, bool, bool), El>>,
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

#[derive(Clone, Debug)]
pub enum SidebarItem {
    Sweep(String),
    Trial(usize),
    Run(usize),
}

#[derive(Default)]
pub struct RunIndex {
    pub visible: Vec<usize>,
    pub selected: Vec<usize>,
    pub sidebar_items: Vec<SidebarItem>,
    pub sweep_map: std::collections::BTreeMap<String, sweeps::SweepSummary>,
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
        let mut options: [BTreeSet<String>; 4] = Default::default();
        let mut keys = BTreeSet::new();
        let mut config = BTreeSet::new();
        let mut sweep_groups: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        let mut sweep_order: Vec<String> = Vec::new();
        for (i, r) in all.iter().enumerate() {
            index.active += usize::from(r["status"] == "running");
            index.hidden += usize::from(s.selection.hidden.contains(id(r)));
            index.drops += r["drops"].as_u64().unwrap_or_default();
            let sw = sweeps::sweep_id(r);
            index.sweeps |= sw.is_some();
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
                if let Some(sw_key) = sw {
                    if !sweep_groups.contains_key(&sw_key) {
                        sweep_order.push(sw_key.clone());
                    }
                    sweep_groups.entry(sw_key).or_default().push(i);
                }
            }
        }
        // Build ranked summaries and interleave sweeps right where their first trial appears.
        let mut emitted_sweeps = BTreeSet::new();
        for (k, idxs) in sweep_groups {
            let summary = sweeps::SweepSummary::build(s, k.clone(), idxs);
            index.sweep_map.insert(k, summary);
        }
        let _ = sweep_order;
        for &i in &index.visible {
            let r = &all[i];
            if let Some(sw_key) = sweeps::sweep_id(r) {
                if emitted_sweeps.insert(sw_key.clone()) {
                    index.sidebar_items.push(SidebarItem::Sweep(sw_key.clone()));
                    if s.expanded_sweeps.contains(&sw_key) {
                        if let Some(sw) = index.sweep_map.get(&sw_key) {
                            for &ti in &sw.runs {
                                index.sidebar_items.push(SidebarItem::Trial(ti));
                            }
                        }
                    }
                }
            } else {
                index.sidebar_items.push(SidebarItem::Run(i));
            }
        }
        index.filters = options.map(|mut set| {
            set.insert(String::new());
            set.into_iter().collect()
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
