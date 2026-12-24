// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! SIMILERA Web (report 78): `exec::run` in a browser build. There are no processes in a browser: the tool is run by the host, the
//! JavaScript function `globalThis.simileraHost.runTool(requestJson) -> responseJson` (web/js/host.js), which the simulation Worker
//! installs. It runs Icarus Verilog's WebAssembly programs synchronously and reads and writes this module's in-memory file system through
//! the Worker module's `vfs_*` exports. The request and answer are `webproto::ToolReq` and `webproto::ToolResp`.
//!
//! Only `iverilog` and `vvp` are run. Any other tool, and any tool when no host is installed (the page's main thread), is answered here
//! with exit code 127 and the FLW-004 line ("... not available in the browser ..."), without a call. The run folder records (step log,
//! step script, `commands.jsonl`) are written as on the desktop. Output lines reach the sinks when the tool has ended (the call is
//! synchronous), in the order the tool wrote them. Cancel is checked before the start only; the time limit and the dump-size cap are
//! enforced by the host, and so is Stop of a live board run (the page's stop flag, `ToolResp::stopped`, answered as a cancel).

use crate::cmdlog::CmdRecord;
use crate::exec::{fwd, step_script, Exec, ExecResult, LineSink, RunInfo};
use crate::runlog::{self, Run};
use crate::webproto::{self, ToolReq, ToolResp};
use std::sync::atomic::Ordering;
use wasm_bindgen::prelude::*;
use web_time::Instant;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = simileraHost, js_name = runTool)]
    fn host_run_tool(req: &str) -> Result<String, JsValue>;
}

fn record(run: &Option<Run>, x: &Exec, name: &str, rc: Option<i32>, secs: f32) {
    if let Some(r) = run.as_ref() {
        r.record(&CmdRecord { format: 1, t: crate::timeutil::now().iso(), tool: x.tool.into(), exe: name.into(), args: x.args.to_vec(), cwd: fwd(x.cwd), rc, secs: (secs * 10.0).round() / 10.0, env: "browser".into() });
    }
}

/// Splits the output chunks into lines per stream, in the order they were written, as `exec::pump` does for a process.
struct Lines { buf: [Vec<u8>; 2] }

impl Lines {
    fn feed(&mut self, stream: usize, text: &str, mut emit: impl FnMut(usize, &[u8])) {
        let b = &mut self.buf[stream];
        b.extend_from_slice(text.as_bytes());
        while let Some(i) = b.iter().position(|c| *c == b'\n') {
            let line: Vec<u8> = b.drain(..=i).collect();
            emit(stream, &line);
        }
    }
    fn finish(&mut self, mut emit: impl FnMut(usize, &[u8])) {
        for s in 0..2 { if !self.buf[s].is_empty() { let l = std::mem::take(&mut self.buf[s]); emit(s, &l); } }
    }
}

/// `exec::run` for the browser (see the module notes).
pub fn run(run: &mut Option<Run>, x: &Exec, make_sink: &dyn Fn(bool) -> LineSink) -> ExecResult {
    let t0 = Instant::now();
    let name = x.exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let watch = webproto::take_watch();
    let not_started = |run: &Option<Run>, rc: Option<i32>, why: String| {
        record(run, x, &name, rc, t0.elapsed().as_secs_f32());
        ExecResult { info: RunInfo { ok: false, rc, secs: t0.elapsed().as_secs_f32() }, started: false, timed_out: false, cancelled: false, error: Some(why) }
    };
    if x.cancel.map_or(false, |c| c.load(Ordering::Relaxed)) {
        return ExecResult { info: RunInfo { ok: false, rc: None, secs: 0.0 }, started: false, timed_out: false, cancelled: true, error: None };
    }
    if !webproto::BROWSER_TOOLS.contains(&x.tool) { return not_started(run, Some(127), webproto::not_in_browser_text(x.tool)); }
    let req = ToolReq {
        tool: x.tool.into(), exe: fwd(x.exe), args: x.args.to_vec(), cwd: fwd(x.cwd),
        stdin: x.stdin.map(fwd), stdout_file: x.stdout_file.map(fwd),
        timeout_ms: x.timeout.map(|d| d.as_millis() as u64), watch,
    };
    let Ok(req_json) = serde_json::to_string(&req) else { return not_started(run, None, "the tool call could not be written".into()) };
    let slog = run.as_mut().and_then(|r| { r.write_step_script(r.steps.len() as u32 + 1, x.tool, &step_script(x.exe, x.args, x.cwd, x.stdin, x.stdout_file)); r.begin_step(x.tool).ok() });
    let resp: Result<ToolResp, String> = match host_run_tool(&req_json) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("the simulation host gave an answer that cannot be read: {e}")),
        // no host on this thread (the page's main thread): the same words as a tool that is not in the browser
        Err(_) => Err(format!("{}: {} here: Icarus Verilog runs only in SIMILERA Web's simulation worker", x.tool, webproto::NOT_IN_BROWSER)),
    };
    let resp = match resp {
        Ok(r) => r,
        Err(why) => {
            if let (Some(r), Some(l)) = (run.as_mut(), slog.as_ref()) { r.end_step(l, None, 0.0); }
            return not_started(run, Some(127), why);
        }
    };
    if let Some(why) = resp.error.clone() {
        if let (Some(r), Some(l)) = (run.as_mut(), slog.as_ref()) { r.end_step(l, resp.rc, t0.elapsed().as_secs_f32()); }
        return not_started(run, resp.rc, why);
    }
    let mut sinks = [make_sink(false), make_sink(true)];
    let mut lines = Lines { buf: [vec![], vec![]] };
    let mut emit = |s: usize, line: &[u8]| {
        let n = slog.as_ref().map(|l| (l.n, l.push_raw(line, s == 1)));
        (sinks[s])(&runlog::display(line), n);
    };
    for (stream, text) in &resp.out { lines.feed(if *stream == 2 { 1 } else { 0 }, text, &mut emit); }
    lines.finish(&mut emit);
    let secs = t0.elapsed().as_secs_f32();
    let stopped = resp.timed_out || resp.capped || resp.stopped;
    let rc = if stopped { None } else { resp.rc };
    if let (Some(r), Some(l)) = (run.as_mut(), slog.as_ref()) {
        if let Some(f) = x.stdout_file { let n = crate::fsx::metadata(f).map(|m| m.len()).unwrap_or(0); l.push_raw(format!("stdout redirected to {} ({n} bytes)\n", fwd(f)).as_bytes(), false); }
        r.end_step(l, rc, secs);
    }
    record(run, x, &name, rc, secs);
    ExecResult { info: RunInfo { ok: rc == Some(0), rc, secs }, started: true, timed_out: resp.timed_out, cancelled: resp.capped || resp.stopped, error: None }
}
