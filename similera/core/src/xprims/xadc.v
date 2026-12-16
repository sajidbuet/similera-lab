
// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// SIMILERA's behavioural model of the 7-series XADC (report 66), from the text of AMD UG480 rev 1.11: the DRP, the sequencer modes (default,
// single pass, continuous, single channel; simultaneous and independent run as continuous, with a warning), event mode, averaging across
// passes, the maximum and minimum registers, the alarms and OT. Every action is on a DCLK edge and there are no delays, so the same text runs
// in Icarus, in the Verilator timing testbench and in the fast harness. Values are ideal 16-bit codes (as AMD's simulation model gives).
// From UG480's figures (read 2026-12-09): DRDY three DCLK edges after the edge that samples DEN (Figure 5-3), the 3Fh bits (Figure 3-2).
// SIMILERA's choice: BUSY high for the 22-ADCCLK conversion phase of each 26-ADCCLK cycle (the text gives the phases, not BUSY). The inputs come from the source Rust chose: 0 fixed values, 1 SIM_MONITOR_FILE (converted by SIMILERA), 2 the board's sliders.
module XADC #(
    parameter [15:0] INIT_40 = 16'h0, parameter [15:0] INIT_41 = 16'h0, parameter [15:0] INIT_42 = 16'h0800, parameter [15:0] INIT_43 = 16'h0,
    parameter [15:0] INIT_44 = 16'h0, parameter [15:0] INIT_45 = 16'h0, parameter [15:0] INIT_46 = 16'h0, parameter [15:0] INIT_47 = 16'h0,
    parameter [15:0] INIT_48 = 16'h0, parameter [15:0] INIT_49 = 16'h0, parameter [15:0] INIT_4A = 16'h0, parameter [15:0] INIT_4B = 16'h0,
    parameter [15:0] INIT_4C = 16'h0, parameter [15:0] INIT_4D = 16'h0, parameter [15:0] INIT_4E = 16'h0, parameter [15:0] INIT_4F = 16'h0,
    parameter [15:0] INIT_50 = 16'h0, parameter [15:0] INIT_51 = 16'h0, parameter [15:0] INIT_52 = 16'h0, parameter [15:0] INIT_53 = 16'h0,
    parameter [15:0] INIT_54 = 16'h0, parameter [15:0] INIT_55 = 16'h0, parameter [15:0] INIT_56 = 16'h0, parameter [15:0] INIT_57 = 16'h0,
    parameter [15:0] INIT_58 = 16'h0, parameter [15:0] INIT_59 = 16'h0, parameter [15:0] INIT_5A = 16'h0, parameter [15:0] INIT_5B = 16'h0,
    parameter [15:0] INIT_5C = 16'h0, parameter [15:0] INIT_5D = 16'h0, parameter [15:0] INIT_5E = 16'h0, parameter [15:0] INIT_5F = 16'h0,
    parameter [0:0] IS_CONVSTCLK_INVERTED = 1'b0, parameter [0:0] IS_DCLK_INVERTED = 1'b0,
    parameter SIM_DEVICE = "7SERIES", parameter SIM_MONITOR_FILE = "design.txt"
) (
    output reg BUSY, output reg DRDY, output reg EOC, output reg EOS, output JTAGBUSY, output JTAGLOCKED, output JTAGMODIFIED, output OT,
    output reg [15:0] DO, output [7:0] ALM, output reg [4:0] CHANNEL, output [4:0] MUXADDR,
    input CONVST, input CONVSTCLK, input DCLK, input DEN, input DWE, input RESET, input VN, input VP, input [15:0] DI,
    input [15:0] VAUXN, input [15:0] VAUXP, input [6:0] DADDR
);
    localparam integer SRC = @SRC@;
    localparam [15:0] PAIRS = 16'h@PAIRS@;
    localparam integer DRP_LAT = 3;
    localparam integer LOG_MAX = 100000;
    // ideal codes of 125 and 70 degrees C (OT limit and reset when 53h / 57h are 0000h)
    localparam [15:0] OT125 = 16'hCA3F, OT70 = 16'hAE4F;
    wire clk = DCLK ^ IS_DCLK_INVERTED;
    wire rst = (RESET === 1'b1);
    wire cst = (CONVST === 1'b1) || ((CONVSTCLK ^ IS_CONVSTCLK_INVERTED) === 1'b1);
    assign {JTAGBUSY, JTAGLOCKED, JTAGMODIFIED} = 3'b000;
    assign MUXADDR = 5'd0;

    reg [15:0] r [0:127];
    // ---------------------------------------------------------------- log and warnings
    integer lf = 0, nlog = 0;
    reg [31:0] warned = 32'd0;
    reg [15:0] warned_pair = 16'd0;
    reg [31:0] warned_clamp = 32'd0;
    reg [6:0] chx;
    function [63:0] tps; input dummy; tps = $realtime * 1000.0; endfunction
    task automatic logline(input string s);
        begin
            if (lf != 0 && nlog < LOG_MAX) begin
                $fdisplay(lf, "%0d\t%0s", tps(0), s);
                nlog = nlog + 1;
                if (nlog == LOG_MAX) $fdisplay(lf, "%0d\tcut", tps(0));
                if (nlog % 256 == 0) $fflush(lf);
            end
        end
    endtask
    task automatic say(input string s);
        begin
            $display("SIMILERA xadc: %0s (at %0d ps)", s, tps(0));
            logline({"warn ", s});
            if (lf != 0) $fflush(lf);
        end
    endtask
    // a warning of kind k, once per run
    task automatic warn(input integer k, input string s);
        begin
            if (!warned[k]) begin warned[k] = 1'b1; say(s); end
        end
    endtask

    // ---------------------------------------------------------------- the inputs (microvolts; die temperature in millidegrees C)
    function automatic real nominal(input integer ch);
        case (ch) 0: nominal = 25000.0; 1: nominal = 1.0e6; 2: nominal = 1.8e6; 4: nominal = 1.25e6; 6: nominal = 1.0e6; default: nominal = 0.0; endcase
    endfunction
    // the board's values (shape, offset, amplitude, period ns) of VAUX channel c, or of the die temperature (c = 16)
    function automatic integer env(input integer c, input integer f);
        begin
@ENV@
        end
    endfunction
    function automatic real wave(input integer c);
        integer shape, per;
        real off, amp, x, t;
        begin
            shape = env(c, 0); off = env(c, 1); amp = env(c, 2); per = env(c, 3);
            if (shape == 0 || per <= 0) wave = off;
            else begin
                t = $realtime / per; x = t - $floor(t);
                case (shape)
                    1: wave = off + amp * $sin(6.283185307179586 * x);
                    2: wave = off + amp * ((x < 0.25) ? 4.0 * x : (x < 0.75) ? 2.0 - 4.0 * x : 4.0 * x - 4.0);
                    default: wave = off + ((x < 0.5) ? amp : -amp);
                endcase
            end
        end
    endfunction
    // SIM_MONITOR_FILE, converted by SIMILERA: rows of "time_ps v0 .. v31" (values by channel number, microvolts or millidegrees)
    integer mon_fd = 0, mon_n, k;
    reg mon_more = 1'b0;
    reg [63:0] mon_t;
    integer mon_v;
    real mon_cur [0:31];
    real mon_nxt [0:31];
    task mon_read;
        begin
            mon_n = $fscanf(mon_fd, "%d", mon_t);
            mon_more = (mon_n == 1);
            for (k = 0; k < 32 && mon_more; k = k + 1) begin mon_n = $fscanf(mon_fd, "%d", mon_v); mon_nxt[k] = mon_v; end
        end
    endtask
    task mon_step;
        begin
            while (mon_more && mon_t <= tps(0)) begin
                for (k = 0; k < 32; k = k + 1) mon_cur[k] = mon_nxt[k];
                mon_read;
            end
        end
    endtask
    function automatic real in_val(input integer ch);
        begin
            if (SRC == 1) in_val = mon_cur[ch];
            else if (SRC == 2 && ch == 0) in_val = wave(16);
            else if (SRC == 2 && ch >= 16) in_val = PAIRS[ch - 16] ? wave(ch - 16) : 0.0;
            else in_val = nominal(ch);
        end
    endfunction
    // the ideal 16-bit code of channel ch (unipolar, or two's complement when bipolar), and whether it was clamped
    reg [15:0] cv_code;
    reg cv_clamp;
    task convert(input integer ch, input reg bip);
        real v, c;
        begin
            v = in_val(ch); cv_clamp = 1'b0;
            if (ch == 0) c = (v + 273150.0) * 65536.0 / 503975.0;
            else if (ch == 1 || ch == 2 || ch == 4 || ch == 5 || ch == 6) c = v * 65536.0 / 3.0e6;
            else c = v * 65536.0 / 1.0e6;
            c = $floor(c + 0.5);
            if (bip && (ch == 3 || ch >= 16)) begin
                if (c > 32767.0) begin c = 32767.0; cv_clamp = 1'b1; end
                if (c < -32768.0) begin c = -32768.0; cv_clamp = 1'b1; end
                if (c < 0.0) c = c + 65536.0;
            end else begin
                if (c > 65535.0) begin c = 65535.0; cv_clamp = 1'b1; end
                if (c < 0.0) begin c = 0.0; cv_clamp = 1'b1; end
            end
            cv_code = $rtoi(c);
        end
    endtask

    // ---------------------------------------------------------------- the sequencer
    integer seq [0:24];
    integer seq_n = 0, idx = 0, pass = 0, phase = 0, cnt = 0, cur_ch = 0, cur_pass = 0, cd = 2;
    reg cur_last = 1'b0, cur_bip = 1'b0, sp_done = 1'b0, cst_q = 1'b0;
    reg [15:0] cur_code;
    real acc [0:31];
    integer nacc [0:31];
    // the result on its way to the status register (16 DCLKs after BUSY falls)
    reg res_v = 1'b0, res_last = 1'b0, res_bip = 1'b0;
    integer res_cnt = 0, res_ch = 0, res_pass = 0;
    reg [15:0] res_code;
    // alarms
    reg [3:0] alm_raw = 4'd0;
    reg ot_raw = 1'b0;
    // the DRP access in progress
    reg pend = 1'b0, pw = 1'b0;
    reg [6:0] pa;
    reg [15:0] pd;
    integer plat = 0, cnt20 = 0;
    real t_last = 0.0, dper = 0.0;

    function [3:0] seqmode; input dummy; seqmode = r[7'h41][15:12]; endfunction
    function is_default; input dummy; is_default = (seqmode(0) == 4'd0) || (seqmode(0) >= 4'd12); endfunction
    function single_ch; input dummy; single_ch = (seqmode(0) == 4'd3) || (seqmode(0) == 4'd1 && sp_done); endfunction
    function event_mode; input dummy; event_mode = !is_default(0) && r[7'h40][9]; endfunction
    // default mode and event mode, kept up to date when 40h or 41h is written (read on every DCLK edge)
    reg dflt_q = 1'b1, evm_q = 1'b0;
    task upd_mode; begin dflt_q = is_default(0); evm_q = event_mode(0); end endtask
    // a channel's bit in a register pair laid out like 48h/49h
    function chbit(input [6:0] base, input integer ch);
        chbit = (ch == 8) ? r[base][0] : (ch < 7) ? r[base][8 + ch] : (ch >= 16) ? r[base + 7'd1][ch - 16] : 1'b0;
    endfunction
    function integer avg_n(input integer ch);
        integer n;
        begin
            n = (r[7'h40][13:12] == 2'd1) ? 16 : (r[7'h40][13:12] == 2'd2) ? 64 : (r[7'h40][13:12] == 2'd3) ? 256 : 1;
            if (ch == 8) avg_n = 1;
            else if (is_default(0)) avg_n = 16;
            else if (single_ch(0)) avg_n = n;
            else avg_n = chbit(7'h4A, ch) ? n : 1;
        end
    endfunction
    function ch_bip(input integer ch);
        ch_bip = is_default(0) ? 1'b0 : single_ch(0) ? r[7'h40][10] : chbit(7'h4C, ch);
    endfunction
    function ch_acq(input integer ch);
        ch_acq = is_default(0) ? 1'b0 : single_ch(0) ? r[7'h40][8] : chbit(7'h4E, ch);
    endfunction
    task build_seq;
        integer b;
        begin
            seq_n = 0;
            if (is_default(0)) begin seq[0] = 8; seq[1] = 0; seq[2] = 1; seq[3] = 2; seq[4] = 6; seq_n = 5; end
            else if (single_ch(0)) begin seq[0] = r[7'h40][4:0]; seq_n = 1; end
            else begin
                if (r[7'h48][0]) begin seq[seq_n] = 8; seq_n = seq_n + 1; end
                for (b = 0; b < 7; b = b + 1) if (r[7'h48][8 + b]) begin seq[seq_n] = b; seq_n = seq_n + 1; end
                for (b = 0; b < 16; b = b + 1) if (r[7'h49][b]) begin seq[seq_n] = 16 + b; seq_n = seq_n + 1; end
                if (seq_n == 0) warn(10, "the channel sequence (48h, 49h) is empty: no conversions");
            end
        end
    endtask
    function any_avg; input dummy;
        integer j;
        begin any_avg = 1'b0; for (j = 0; j < seq_n; j = j + 1) if (seq[j] != 8 && avg_n(seq[j]) > 1) any_avg = 1'b1; end
    endfunction
    task restart;
        integer j;
        begin
            idx = 0; pass = 0; phase = 0; cnt = 0; sp_done = 1'b0; res_v = 1'b0; BUSY = 1'b0;
            for (j = 0; j < 32; j = j + 1) begin acc[j] = 0.0; nacc[j] = 0; end
            if (seqmode(0) >= 4'd4 && seqmode(0) < 4'd12) warn(11, "simultaneous and independent sampling are not modelled: the sequence runs as in continuous mode");
            build_seq;
        end
    endtask
    task start_conv;
        integer ch;
        begin
            if (seq_n > 0) begin
                ch = seq[idx];
                cur_ch = ch; cur_last = (idx == seq_n - 1); cur_pass = pass; cur_bip = ch_bip(ch);
                if (SRC == 1) mon_step;
                if (ch != 8) begin
                    convert(ch, cur_bip); cur_code = cv_code;
                    if (cv_clamp && !warned_clamp[ch]) begin
                        warned_clamp[ch] = 1'b1; chx = ch;
                        say($sformatf("channel %02hh: the input is outside the range of its mode (%0s) and is clamped", chx, cur_bip ? "bipolar, -0.5 to 0.5 V" : "unipolar, 0 to 1 V"));
                    end
                end
                if (dper > 0.0 && 1000.0 / (dper * cd) > 26.0) warn(13, $sformatf("ADCCLK is %.1f MHz (DCLK %.1f MHz / %0d), above 26 MHz", 1000.0 / (dper * cd), 1000.0 / dper, cd));
                BUSY = 1'b1; phase = 1; cnt = ((ch == 8) ? 88 : 22) * cd;
                idx = idx + 1;
                if (idx >= seq_n) begin
                    idx = 0; pass = pass + 1;
                    if (seqmode(0) == 4'd1 && !sp_done) begin sp_done = 1'b1; build_seq; end
                    else if (!is_default(0)) build_seq;   // a change of 40h, 48h or 49h applies from the next pass
                end
            end
        end
    endtask
    task write_result(input integer ch, input [15:0] code);
        integer m;
        begin
            r[ch] = code;
            m = (ch == 0) ? 0 : (ch == 1) ? 1 : (ch == 2) ? 2 : (ch == 6) ? 3 : -1;
            if (m >= 0) begin
                if (code > r[7'h20 + m]) r[7'h20 + m] = code;
                if (code < r[7'h24 + m]) r[7'h24 + m] = code;
            end
            case (ch)
                0: begin
                    if (code[15:4] > r[7'h50][15:4]) alm_raw[0] = 1'b1; else if (code[15:4] < r[7'h54][15:4]) alm_raw[0] = 1'b0;
                    if (code[15:4] > ((r[7'h53] == 16'h0) ? OT125[15:4] : r[7'h53][15:4])) begin
                        if (!ot_raw && r[7'h53][3:0] == 4'h3 && !r[7'h41][0]) warn(14, "OT with automatic shutdown (53h[3:0] = 0011b): on the board the FPGA would shut down 10 ms later; the model goes on");
                        ot_raw = 1'b1;
                    end else if (code[15:4] < ((r[7'h57] == 16'h0) ? OT70[15:4] : r[7'h57][15:4])) ot_raw = 1'b0;
                end
                1: alm_raw[1] = (code[15:4] > r[7'h51][15:4]) || (code[15:4] < r[7'h55][15:4]);
                2: alm_raw[2] = (code[15:4] > r[7'h52][15:4]) || (code[15:4] < r[7'h56][15:4]);
                6: alm_raw[3] = (code[15:4] > r[7'h58][15:4]) || (code[15:4] < r[7'h5C][15:4]);
                default: ;
            endcase
        end
    endtask
    task finish_result;
        integer n;
        real s, mean;
        begin
            EOC = 1'b1;
            if (res_ch != 8) begin
                n = avg_n(res_ch);
                if (n <= 1) write_result(res_ch, res_code);
                else begin
                    s = (res_bip && res_code[15]) ? res_code - 65536.0 : res_code;
                    acc[res_ch] = acc[res_ch] + s; nacc[res_ch] = nacc[res_ch] + 1;
                    if (nacc[res_ch] >= n) begin
                        mean = $floor(acc[res_ch] / n);
                        if (mean < 0.0) mean = mean + 65536.0;
                        write_result(res_ch, $rtoi(mean));
                        acc[res_ch] = 0.0; nacc[res_ch] = 0;
                    end
                end
            end
            // EOS after the last channel of a pass, and with averaging only once all the samples are in
            if (res_last) EOS = !any_avg(0) || ((res_pass + 1) % avg_amount(0) == 0);
        end
    endtask
    function integer avg_amount; input dummy;
        avg_amount = is_default(0) ? 16 : (r[7'h40][13:12] == 2'd1) ? 16 : (r[7'h40][13:12] == 2'd2) ? 64 : (r[7'h40][13:12] == 2'd3) ? 256 : 1;
    endfunction
    // the alarm outputs (registered: they change on DCLK edges, like everything else here)
    reg [7:0] alm_q = 8'd0;
    reg ot_q = 1'b0;
    task upd_out;
        reg [3:0] en;
        begin
            en = dflt_q ? 4'b0000 : ~{r[7'h41][8], r[7'h41][3], r[7'h41][2], r[7'h41][1]};
            alm_q = {|(alm_raw & en), 3'b000, alm_raw & en};
            ot_q = ot_raw && !r[7'h41][0];
        end
    endtask
    task drp_do;
        reg [3:0] old;
        begin
            if (!pw) begin
                // 3Fh (UG480 Figure 3-2): JTGD bit 11, JTGR bit 10 (0), REF bit 9 (1), ALM6-ALM3 bits 7-4, OT bit 3, ALM2-ALM0 bits 2-0
                DO = (pa == 7'h3F) ? {4'd0, 1'b0, 1'b0, 1'b1, 1'b0, alm_q[6:3], ot_q, alm_q[2:0]} : r[pa];
                logline($sformatf("drp rd %02hh %04hh", pa, DO));
                if (SRC == 2 && pa >= 7'h10 && pa <= 7'h1F && !PAIRS[pa - 7'h10] && !warned_pair[pa - 7'h10]) begin
                    warned_pair[pa - 7'h10] = 1'b1;
                    say($sformatf("a read of %02hh (VAUX%0d), which has no JXADC pair on this board: it reads 0 V", pa, pa - 7'h10));
                end
            end else begin
                logline($sformatf("drp wr %02hh %04hh", pa, pd));
                if (pa < 7'h40) warn(16, $sformatf("a write to the status register %02hh is ignored", pa));
                else begin
                    old = r[7'h41][15:12];
                    r[pa] = pd;
                    upd_mode;
                    if (pa == 7'h41 && pd[15:12] != old) restart;
                    if (pa == 7'h42 && pd[15:8] < 8'd2) warn(17, "the clock divider CD (42h) is below 2: 2 is used");
                end
            end
            DRDY = 1'b1;
        end
    endtask

    initial begin
        for (k = 0; k < 64; k = k + 1) r[k] = 16'h0000;
        for (k = 7'h24; k < 7'h28; k = k + 1) r[k] = 16'hFFFF;
        {r[7'h40], r[7'h41], r[7'h42], r[7'h43], r[7'h44], r[7'h45], r[7'h46], r[7'h47]} = {INIT_40, INIT_41, INIT_42, INIT_43, INIT_44, INIT_45, INIT_46, INIT_47};
        {r[7'h48], r[7'h49], r[7'h4A], r[7'h4B], r[7'h4C], r[7'h4D], r[7'h4E], r[7'h4F]} = {INIT_48, INIT_49, INIT_4A, INIT_4B, INIT_4C, INIT_4D, INIT_4E, INIT_4F};
        {r[7'h50], r[7'h51], r[7'h52], r[7'h53], r[7'h54], r[7'h55], r[7'h56], r[7'h57]} = {INIT_50, INIT_51, INIT_52, INIT_53, INIT_54, INIT_55, INIT_56, INIT_57};
        {r[7'h58], r[7'h59], r[7'h5A], r[7'h5B], r[7'h5C], r[7'h5D], r[7'h5E], r[7'h5F]} = {INIT_58, INIT_59, INIT_5A, INIT_5B, INIT_5C, INIT_5D, INIT_5E, INIT_5F};
        for (k = 7'h60; k < 128; k = k + 1) r[k] = 16'h0000;
        BUSY = 1'b0; DRDY = 1'b0; EOC = 1'b0; EOS = 1'b0; DO = 16'h0000; CHANNEL = 5'd0;
        for (k = 0; k < 32; k = k + 1) begin mon_cur[k] = nominal(k); mon_nxt[k] = nominal(k); end
        lf = $fopen("@LOG@", "w");
        // the configuration at the start, for the GUI's DRP list (units: bipolar or not)
        logline($sformatf("init 40h %04hh 41h %04hh 42h %04hh 4ch %04hh 4dh %04hh", r[7'h40], r[7'h41], r[7'h42], r[7'h4C], r[7'h4D]));
        if (SRC == 1) begin
            mon_fd = $fopen("@MON@", "r");
            if (mon_fd == 0) $display("SIMILERA xadc: cannot read @MON@ (the converted SIM_MONITOR_FILE): fixed values are used");
            else mon_read;
        end
        cd = (INIT_42[15:8] < 8'd2) ? 2 : INIT_42[15:8];
        upd_mode;
        restart;
        $display("SIMILERA xadc %m: SIMILERA's XADC model (UG480's text, not the silicon); inputs: %0s", SRC == 2 ? "the board's sliders" : SRC == 1 ? "SIM_MONITOR_FILE" : "fixed values (25 C, VCCINT 1.0 V, VCCAUX 1.8 V, VCCBRAM 1.0 V, VAUX 0 V)");
        if (INIT_42[15:8] < 8'd2) warn(17, "the clock divider CD (42h) is below 2: 2 is used");
    end

    assign ALM = alm_q;
    assign OT = ot_q;

    always @(posedge clk or posedge rst) begin
        if (rst) begin
            restart;
            for (k = 7'h20; k < 7'h24; k = k + 1) r[k] = 16'h0000;
            for (k = 7'h24; k < 7'h28; k = k + 1) r[k] = 16'hFFFF;
            pend = 1'b0; cnt20 = 0; DRDY = 1'b0; EOC = 1'b0; EOS = 1'b0;
        end else begin
            if (t_last > 0.0) dper = $realtime - t_last;
            t_last = $realtime;
            DRDY = 1'b0; EOC = 1'b0; EOS = 1'b0;
            cd = (r[7'h42][15:8] < 8'd2) ? 2 : r[7'h42][15:8];
            if (cnt20 < 20) cnt20 = cnt20 + 1;
            // the DRP: an access is answered DRP_LAT edges after DEN, and not before the 20th edge
            if (pend) begin
                if (plat > 1) plat = plat - 1;
                else if (cnt20 >= 20) begin pend = 1'b0; drp_do; end
            end
            if (DEN === 1'b1) begin
                if (pend) warn(18, "DEN while a DRP access is still pending: ignored");
                else begin pend = 1'b1; plat = DRP_LAT; pa = DADDR; pw = (DWE === 1'b1); pd = DI; end
            end
            // the result 16 DCLKs after BUSY fell
            if (res_v) begin
                if (res_cnt > 1) res_cnt = res_cnt - 1;
                else begin res_v = 1'b0; finish_result; end
            end
            // the converter
            case (phase)
                0: begin
                    if (evm_q) begin
                        if (cst && !cst_q) start_conv;
                    end else start_conv;
                end
                1: begin
                    if (evm_q && cst && !cst_q) warn(19, "CONVST during a conversion: ignored");
                    if (cnt > 1) cnt = cnt - 1;
                    else begin
                        BUSY = 1'b0; CHANNEL = cur_ch[4:0];
                        res_v = 1'b1; res_cnt = 16; res_ch = cur_ch; res_code = cur_code; res_last = cur_last; res_pass = cur_pass; res_bip = cur_bip;
                        if (evm_q) phase = 0;
                        else begin phase = 2; cnt = (ch_acq(cur_ch) ? 10 : 4) * cd; end
                    end
                end
                default: begin
                    if (cnt > 1) cnt = cnt - 1;
                    else begin phase = 0; start_conv; end
                end
            endcase
            cst_q = cst;
        end
        upd_out;
    end
endmodule
