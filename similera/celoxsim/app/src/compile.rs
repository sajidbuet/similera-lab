//! Celox: a design's sources to the kernels and the layout that `similera_fastsim::module` needs (the native form of `build` in
//! `web/js/fast/engine.js` and of the browser build's wrapper crate).
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use crate::initial_memory::initial_memory_bytes;
use celox::{MemoryLayoutMode, OptLevel, OptimizeOptions, UpdateEntry, wasm_codegen};
use similera_fastsim::module::{Built, Edge, Kernel, MAX_KERNELS, Signal};
use std::{collections::HashMap, path::Path};

pub fn compile(top: &str, files: &[(String, String)], four: bool) -> Result<Built, String> {
    let src: Vec<(&str, &Path)> = files.iter().map(|(n, t)| (t.as_str(), Path::new(n.as_str()))).collect();
    let opts = OptimizeOptions::new(OptLevel::O1).with_compile_threads(1);
    let (prog, _) = celox::compile_sv_to_sir_with_diagnostic_policy(&src, top, &[], &[], four, &Default::default(), None, None, None, None, &[], &opts, &Default::default())
        .map_err(|e| format!("Celox: {e}"))?;
    let l = prog.into_laid_out_with_mode(four, MemoryLayoutMode::ElementStrided);
    if !l.sir.processes.is_empty() { return Err(format!("the design needs the timed runtime ({} processes)", l.sir.processes.len())); }
    let u32_of = |v: usize| u32::try_from(v).map_err(|_| "the design needs too much memory".to_string());
    // the layout
    let y = l.layout(); let mut sig = HashMap::new();
    for a in l.design.state_objects.keys() {
        let Some(&o) = y.offsets.get(a) else { continue }; let w = y.widths.get(a).copied().unwrap_or(0); let arr = y.unpacked_arrays.get(a);
        let array = match arr { Some(q) => Some([u32_of(q.element_width)?, u32_of(q.element_stride)?, u32_of(q.element_count)?]), None => None };
        sig.insert(l.get_path(a), Signal {
            offset: u32_of(o)?, width: u32_of(w)?, bytes: u32_of(y.plane_size(a))?, fill: if arr.is_some() || w % 8 == 0 { 0 } else { (1 << (w % 8)) - 1 },
            four: four && y.is_4states.get(a).copied().unwrap_or(false), array,
        });
    }
    let mut regions = vec![y.working_base_offset, y.sparse_base_offset, y.sparse_active_bits_offset, y.triggered_bits_offset, y.scratch_base_offset, y.merged_total_size];
    regions.extend(y.offsets.values()); regions.extend(y.working_offsets.values().map(|o| y.working_base_offset + o)); regions.extend(y.sparse_offsets.values().map(|o| y.sparse_base_offset + o));
    for s in y.sparse_layouts.values() { regions.push(s.dirty_words_offset); regions.push(s.summary_words_offset); }
    regions.sort(); regions.dedup();
    let planes = if four {
        let mut v: Vec<[u32; 4]> = vec![];
        for (a, o, st) in y.offsets.iter().map(|(a, &o)| (a, o, 0)).chain(y.working_offsets.iter().map(|(a, &o)| (a, y.working_base_offset + o, 1))) {
            if !y.is_4states.get(a).copied().unwrap_or(false) { continue; } let n = y.plane_size(a);
            match y.unpacked_arrays.get(a) {
                None => v.push([u32_of(o + n)?, u32_of(n)?, u32_of(y.widths[a])?, st]),
                Some(q) => for k in 0..q.element_count.min(256) { v.push([u32_of(o + n + k * q.element_stride)?, u32_of(q.element_width.div_ceil(8))?, u32_of(q.element_width)?, st]); }
            }
        }
        Some(v)
    } else { None };
    // the kernels: every clock with its signal and edge, from Celox's plans; an event's own plan comes before one that another event names
    let plans = celox::edge_plans(&l).events; let mut plan: HashMap<&str, (u32, bool, &str)> = HashMap::new();
    for (k, p) in &plans {
        plan.insert(k, (u32_of(p.signal.offset)?, p.signal.four_state, p.edge));
        for d in p.domains.iter().chain(&p.gated) { plan.entry(&d.event).or_insert((u32_of(d.signal.offset)?, d.signal.four_state, d.edge)); }
    }
    let code = |entry: UpdateEntry| -> Vec<(String, Vec<u8>)> { l.sir.updates.groups(entry).map(|(a, u)| (l.get_path(a), wasm_codegen::compile_units(u, y, four, false).bytes)).collect() };
    let find = |list: &[(String, Vec<u8>)], n: &str| list.iter().find(|q| q.0 == n).map(|q| q.1.clone()).unwrap_or_default();
    let (whole, sample, publish) = (code(UpdateEntry::Transition), code(UpdateEntry::Sample), code(UpdateEntry::Publish));
    if whole.len() > MAX_KERNELS { return Err(format!("too many clocks ({})", whole.len())); }
    let mut kernels = vec![];
    for (name, tr) in &whole {
        let &(off, f, edge) = plan.get(name.as_str()).ok_or_else(|| format!("no plan for the clock {name}"))?;
        kernels.push(Kernel { name: name.clone(), off, four: f, edge: Edge::parse(edge), tr: tr.clone(), sa: find(&sample, name), pu: find(&publish, name) });
    }
    if kernels.len() > 1 && kernels.iter().any(|k| k.sa.is_empty() || k.pu.is_empty()) { return Err("a clock without split kernels".into()); }
    let comb = wasm_codegen::compile_units(&l.sir.updates.observe, y, four, false).bytes;
    Ok(Built { comb, kernels, image: initial_memory_bytes(&l, y, four, None), total: u32_of(y.merged_total_size)?, sig, regions: Some(regions.into_iter().map(u32_of).collect::<Result<_, _>>()?), planes, four })
}
