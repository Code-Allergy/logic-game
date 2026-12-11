// The reference 2A03 APU, stage A (docs/console-audio-plan.md): the two
// pulse channels, the frame counter, `$4015`, the frame IRQ and the mixer
// of the pulse half, hand-written one module per block like the PPU
// (`ppu_ref.v`). `nes/model/apu.py` is its cycle-accurate model and the
// circuit is checked against it tick for tick (`nes/model/apu_check.py`);
// read that file's docstring for the timing rules (the frame counter's
// cycle numbers, the $4017 delay, the length counter's reload rule).
//
// One tick is one PPU dot; `ce` marks the tick that commits a CPU cycle,
// and every register here updates only on it (so the compiler knows the
// whole APU holds on the other two ticks of three). The APU's own half
// rate (an "APU cycle", one in two CPU cycles) is `phase`. The CPU bus is
// the system bus (the DMA unit's while it copies): `a`, `rw`, `d`. The
// side effects of an access (a register write, the read of $4015 that
// clears the frame flag) take place in the `ce` tick, as design rule 3 says;
// `rd` and `rd15` are combinational on the address, so the console can
// select the read data in the same cycle. `res` (the reset button and the
// power-on reset) is sampled on `ce`, as the CPU's is.
//
// Registers: $4000-$4003 pulse 1, $4004-$4007 pulse 2 (the sweep of pulse 1
// negates by ones' complement, pulse 2's by two's), $4008 and $400B the
// triangle's length halt and load, $400C and $400F the noise channel's (the
// channels themselves are stage B), $4015 the channel enables (bits 0-3;
// DMC, bit 4, is stage C), $4017 the frame counter. Reading $4015 gives
// bits 0-3 (length counter not zero) and 6 (frame IRQ flag, cleared by the
// read); bit 5 is the open bus, which the console supplies.

// The four length counters (pulse 1 and 2, triangle, noise): each is the
// 32-entry table, the halt flag, the enable bit ($4015) and the 8-bit
// counter. A reload is lost in the cycle the half-frame clock changed the
// counter; a halt write takes effect after it. The counters change only in
// a cycle with a half-frame clock, a write that concerns them or a reset
// (`go`), and are one region of the compiled code that runs then and not
// in the other cycles. `nz` (counter not zero) is a register too.
// `we` is a write to $4000-$401F in this cycle (with `ce`), `r` its register:
// $4003, $4007, $400B and $400F load a length (`d[7:3]` is the table index),
// $4000, $4004, $4008 (bit 7) and $400C write a halt flag, $4015 the enables.
module apu_lens (input clk, input ce, input evt, input res, input half, input we, input [4:0] r,
                 input [7:0] d, output [3:0] nz, output [3:0] halt);
  reg [7:0] tbl [0:31];
  initial begin
    tbl[0] = 8'd10;  tbl[1] = 8'd254; tbl[2] = 8'd20;  tbl[3] = 8'd2;
    tbl[4] = 8'd40;  tbl[5] = 8'd4;   tbl[6] = 8'd80;  tbl[7] = 8'd6;
    tbl[8] = 8'd160; tbl[9] = 8'd8;   tbl[10] = 8'd60; tbl[11] = 8'd10;
    tbl[12] = 8'd14; tbl[13] = 8'd12; tbl[14] = 8'd26; tbl[15] = 8'd14;
    tbl[16] = 8'd12; tbl[17] = 8'd16; tbl[18] = 8'd24; tbl[19] = 8'd18;
    tbl[20] = 8'd48; tbl[21] = 8'd20; tbl[22] = 8'd96; tbl[23] = 8'd22;
    tbl[24] = 8'd192; tbl[25] = 8'd24; tbl[26] = 8'd72; tbl[27] = 8'd26;
    tbl[28] = 8'd16; tbl[29] = 8'd28; tbl[30] = 8'd32; tbl[31] = 8'd30;
  end
  wire [7:0] reload = tbl[d[7:3]];
  reg [31:0] cnt;
  reg [3:0] nz_q, halt_q, en;
  assign nz = nz_q;
  assign halt = halt_q;
  wire [3:0] load = {4{we}} & {r == 5'h0F, r == 5'h0B, r == 5'h07, r == 5'h03};
  wire [3:0] hwe = {4{we}} & {r == 5'h0C, r == 5'h08, r == 5'h04, r == 5'h00};
  wire [3:0] hd = {d[5], d[7], d[5], d[5]};
  wire ewe = we & (r == 5'h15);
  wire [3:0] clocked = {4{half}} & nz_q & ~halt_q;
  wire [3:0] take = load & en & ~clocked;           // the reload is not lost
  wire [3:0] zero = {4{ewe}} & ~d[3:0];             // $4015 disables it
  // next value of each counter, as a sum of masked terms (no `x ? y : x`, which
  // would make every byte a register with its own enable)
  function [7:0] nxt(input [7:0] c, input rs, input zr, input tk, input ck, input [7:0] rl);
    nxt = ({8{~rs & ~zr & tk}} & rl) | ({8{~rs & ~zr & ~tk & ck}} & (c - 8'd1))
        | ({8{~rs & ~zr & ~tk & ~ck}} & c);
  endfunction
  wire [7:0] n0 = nxt(cnt[7:0], res, zero[0], take[0], clocked[0], reload);
  wire [7:0] n1 = nxt(cnt[15:8], res, zero[1], take[1], clocked[1], reload);
  wire [7:0] n2 = nxt(cnt[23:16], res, zero[2], take[2], clocked[2], reload);
  wire [7:0] n3 = nxt(cnt[31:24], res, zero[3], take[3], clocked[3], reload);
  always @(posedge clk) if (evt) begin
    cnt <= {n3, n2, n1, n0};
    nz_q <= {n3 != 8'd0, n2 != 8'd0, n1 != 8'd0, n0 != 8'd0};
    halt_q <= (hwe & hd) | (~hwe & halt_q);
    en <= ~{4{res}} & (({4{ewe}} & d[3:0]) | (~{4{ewe}} & en));
  end
endmodule

// A pulse channel: duty sequencer and timer (on the APU cycle), envelope
// (quarter-frame clock) and sweep (half-frame clock), with the registers
// $4000-$4003 and their writes. `we` is a write to one of those registers in
// this cycle (with `ce`), `rr` which. Everything but the timer changes only in
// a cycle with a write, a quarter-frame or half-frame clock or a step of the
// sequencer (`rare`), so the channel's registers are one word with one enable
// and their next-state logic is a region of the compiled code that runs then
// and not in the other cycles. The sweep's target period and mute (`ok`: not
// muted; stored so that the power-on state, period 0, is muted) are registers
// computed only when the period, shift or negate flag can change; `ones`:
// pulse 1 negates by ones' complement, pulse 2 by two's. `common` is
// quarter | half | a $4015 write | reset: with the channel's own writes and
// steps, `chg` says that something the output depends on changes in this
// cycle (the mixer is recomputed in the next one).
module apu_pulse (input clk, input ce, input evt, input ones, input phase, input quarter, input half,
                  input we, input [1:0] rr, input [7:0] d, input common, input nz, input halt,
                  output [3:0] out, output chg);
  // st: r0 (7:0), r1 (15:8), sweep divider (18:16), reload (19), target (30:20), ok (31),
  // period (42:32), envelope: pending (43), divider (47:44), decay (51:48)
  reg [51:0] st;
  reg [2:0] step;
  reg [10:0] timer;
  wire [7:0] r0 = st[7:0], r1 = st[15:8];
  wire [2:0] sdiv = st[18:16];
  wire reload = st[19], ok = st[31], pending = st[43];
  wire [10:0] tgt = st[30:20], period = st[42:32];
  wire [3:0] ediv = st[47:44], decay = st[51:48];
  wire tick = phase & (timer == 11'd0);
  wire [3:0] w = {4{we}} & (4'd1 << rr);
  // sweep
  wire zero = sdiv == 3'd0;
  wire apply = half & zero & r1[7] & (r1[2:0] != 3'd0) & ok;
  wire sel_d = w[3], sel_t = ~w[3] & apply, sel_q = ~w[3] & ~apply;   // high bits of the period
  wire sel_d2 = w[2], sel_t2 = ~w[2] & apply, sel_q2 = ~w[2] & ~apply;  // low byte
  wire [10:0] period_n = {({3{sel_d}} & d[2:0]) | ({3{sel_t}} & tgt[10:8]) | ({3{sel_q}} & period[10:8]),
                          ({8{sel_d2}} & d) | ({8{sel_t2}} & tgt[7:0]) | ({8{sel_q2}} & period[7:0])};
  wire neg_n = w[1] ? d[3] : r1[3];
  wire [2:0] shift_n = w[1] ? d[2:0] : r1[2:0];
  wire [10:0] delta = period_n >> shift_n;
  wire [11:0] target = {1'b0, period_n} + {neg_n, {11{neg_n}} ^ delta} + {11'd0, neg_n & ~ones};
  wire recompute = w[1] | w[2] | w[3] | apply;
  wire go_div = zero | reload;
  // envelope
  wire ezero = ediv == 4'd0;
  wire [3:0] vol = r0[3:0];
  wire [3:0] dec_decay = decay - 4'd1;
  wire qa = quarter & pending;                              // decay starts again at 15
  wire qb = quarter & ~pending & ezero & (decay != 4'd0);   // decay counts down
  wire qc = quarter & ~pending & ezero & (decay == 4'd0) & halt;   // and loops
  wire rl_n = w[1] | (reload & ~(half & go_div));
  wire [51:0] st_n = {
    // decay
    ({4{qa | qc}} & 4'd15) | ({4{qb}} & dec_decay) | ({4{~(qa | qb | qc)}} & decay),
    // envelope divider
    ({4{quarter & (pending | ezero)}} & vol) | ({4{quarter & ~pending & ~ezero}} & (ediv - 4'd1))
      | ({4{~quarter}} & ediv),
    // pending
    w[3] | (pending & ~quarter),
    // period
    period_n,
    // ok, target
    (recompute & (period_n >= 11'd8) & (neg_n | ~target[11])) | (~recompute & ok),
    ({11{recompute}} & target[10:0]) | ({11{~recompute}} & tgt),
    // reload flag and divider
    rl_n,
    ({3{half & go_div}} & r1[6:4]) | ({3{half & ~go_div}} & (sdiv - 3'd1)) | ({3{~half}} & sdiv),
    // r1, r0
    ({8{w[1]}} & d) | ({8{~w[1]}} & r1),
    ({8{w[0]}} & d) | ({8{~w[0]}} & r0)};
  always @(posedge clk) begin
    if (evt) st <= st_n;
    if (ce & phase) timer <= (timer == 11'd0) ? period : timer - 11'd1;
    // a $4003 write restarts the sequence, a tick moves it (outside `evt`: a
    // muted channel at period 0 ticks every APU cycle and must cost nothing)
    if (ce & (w[3] | tick)) step <= w[3] ? 3'd0 : step - 3'd1;
  end
  // the duty sequencer's output bit: {duty, step} picks a bit of the table
  wire [3:0] volume = r0[4] ? vol : decay;
  wire seq = (32'h3FF0_C080 >> {r0[7:6], step}) & 1'b1;
  assign out = (seq & nz & ok) ? volume : 4'd0;
  assign chg = we | (tick & ok & nz) | common;
endmodule

// The triangle channel: the linear counter (quarter-frame clock) and its
// registers ($4008, $400A, $400B; `we` is a write to $4008-$400B in this
// cycle with `ce`, `rr` which) are one word on the shared event enable; the
// timer counts every CPU cycle and the 5-bit step moves when it expires while
// the length counter (`nz`) and the linear counter are not zero, each with an
// enable of their own. The output holds when the channel is halted. `chg`:
// the output can change in this cycle.
module apu_tri (input clk, input ce, input evt, input res, input quarter, input we, input [1:0] rr,
                input [7:0] d, input nz, output [3:0] out, output chg);
  // st: r8 (7:0), linear counter (14:8), reload flag (15), period (26:16)
  reg [26:0] st;
  reg [10:0] timer;
  reg [4:0] step;
  wire [7:0] r8 = st[7:0];
  wire [6:0] lin = st[14:8];
  wire flag = st[15];
  wire [10:0] period = st[26:16];
  wire w0 = we & (rr == 2'd0), w2 = we & (rr == 2'd2), w3 = we & (rr == 2'd3);
  wire lin_nz = lin != 7'd0;
  wire tick = timer == 11'd0;
  wire stepping = tick & nz & lin_nz;
  wire [6:0] lin_n = ({7{quarter & flag}} & r8[6:0])
                   | ({7{quarter & ~flag & lin_nz}} & (lin - 7'd1))
                   | ({7{~quarter | (~flag & ~lin_nz)}} & lin);
  wire [26:0] st_n = {
    ({3{w3}} & d[2:0]) | ({3{~w3}} & period[10:8]),
    ({8{w2}} & d) | ({8{~w2}} & period[7:0]),
    w3 | (flag & ~(quarter & ~r8[7])),
    lin_n,
    ({8{w0}} & d) | ({8{~w0}} & r8)};
  always @(posedge clk) begin
    if (evt) st <= st_n;
    if (ce) timer <= tick ? period : timer - 11'd1;
    if (ce & stepping) step <= step + 5'd1;
  end
  assign out = step[4] ? step[3:0] : ~step[3:0];
  assign chg = (ce & stepping) | res;
endmodule

// The noise channel: envelope (quarter-frame clock) and registers ($400C,
// $400E, $400F; `we` a write to $400C-$400F, with `ce`) are one word on the
// shared event enable, the period (from the table, on a $400E write) among
// them; the timer steps on the APU cycle and the 15-bit shift register when
// it expires, each with an enable of their own. `loop` is the length counter's
// halt flag, `nz` its not-zero flag.
module apu_noise (input clk, input ce, input evt, input res, input phase, input quarter,
                  input half, input we, input [1:0] rr, input [7:0] d, input common, input nz,
                  input loop, output [3:0] out, output chg);
  // st: r0 (7:0), mode (8), period (19:9), envelope: pending (20), divider (24:21), decay (28:25)
  reg [28:0] st;
  reg [10:0] timer;
  reg [14:0] lfsr_x;                   // the shift register xor 1: it powers on as 1
  reg [10:0] np [0:15];
  initial begin
    np[0] = 11'd1;   np[1] = 11'd3;   np[2] = 11'd7;   np[3] = 11'd15;
    np[4] = 11'd31;  np[5] = 11'd47;  np[6] = 11'd63;  np[7] = 11'd79;
    np[8] = 11'd100; np[9] = 11'd126; np[10] = 11'd189; np[11] = 11'd253;
    np[12] = 11'd380; np[13] = 11'd507; np[14] = 11'd1016; np[15] = 11'd2033;
  end
  wire [7:0] r0 = st[7:0];
  wire mode = st[8];
  wire [10:0] period = st[19:9];
  wire pending = st[20];
  wire [3:0] ediv = st[24:21], decay = st[28:25];
  wire w0 = we & (rr == 2'd0), w2 = we & (rr == 2'd2), w3 = we & (rr == 2'd3);
  wire ezero = ediv == 4'd0;
  wire [3:0] vol = r0[3:0];
  wire qa = quarter & pending;
  wire qb = quarter & ~pending & ezero & (decay != 4'd0);
  wire qc = quarter & ~pending & ezero & (decay == 4'd0) & loop;
  wire [28:0] st_n = {
    ({4{qa | qc}} & 4'd15) | ({4{qb}} & (decay - 4'd1)) | ({4{~(qa | qb | qc)}} & decay),
    ({4{quarter & (pending | ezero)}} & vol) | ({4{quarter & ~pending & ~ezero}} & (ediv - 4'd1))
      | ({4{~quarter}} & ediv),
    w3 | (pending & ~quarter),
    ({11{w2}} & np[d[3:0]]) | ({11{~w2}} & period),
    ({1{w2}} & d[7]) | ({1{~w2}} & mode),
    ({8{w0}} & d) | ({8{~w0}} & r0)};
  wire [14:0] lfsr = lfsr_x ^ 15'd1;
  wire tick = phase & (timer == 11'd0);
  wire fb = lfsr[0] ^ (mode ? lfsr[6] : lfsr[1]);
  always @(posedge clk) begin
    if (evt) st <= st_n;
    if (ce & phase) timer <= (timer == 11'd0) ? period : timer - 11'd1;
    if (ce & tick) lfsr_x <= {fb, lfsr[14:1]} ^ 15'd1;
  end
  wire [3:0] volume = r0[4] ? vol : decay;
  assign out = (~lfsr[0] & nz) ? volume : 4'd0;
  assign chg = we | (ce & tick & nz) | common;
endmodule

// The frame counter: a down counter to the next step of the sequence (the
// flags of that step are held in `fl`: quarter, half, irq set, wrap), the
// clocks the steps give the channels, the IRQ flag, and the delayed effect
// of a $4017 write. `rom` has, for each (mode, step), the cycles from that
// step to the next one less one (in bits 17:4), then the next step's flags.
// `we` (a write to $4000-$401F, with `ce`) and `r` (its register; $4017 is the
// frame counter's) and `rd15` (a read of $4015, with `ce`) are the bus.
module apu_frame (input clk, input ce, input evt, input res, input phase, input we, input [4:0] r,
                  input [7:0] d, input rd15, output quarter, output half, output irq, output busy);
  reg [13:0] cnt;
  reg [2:0] step;
  reg nq, nh, ni, nw;                 // the flags of the next step: quarter, half, irq set, wrap
  reg [2:0] delay;
  reg mode, pend, inhibit, flag;
  reg [17:0] rom [0:15];
  initial begin
    // mode 0: 7457 q, 14913 q+h, 22371 q, 29828 irq, 29829 q+h+irq, 29830 irq and wrap
    rom[0] = {14'd7455, 4'b1100};  rom[1] = {14'd7457, 4'b1000}; rom[2] = {14'd7456, 4'b0010};
    rom[3] = {14'd0, 4'b1110};     rom[4] = {14'd0, 4'b0011};    rom[5] = 18'd0;
    rom[6] = 18'd0;                rom[7] = 18'd0;
    // mode 1: 7457 q, 14913 q+h, 22371 q, 37281 q+h, 37282 wrap
    rom[8] = {14'd7455, 4'b1100};  rom[9] = {14'd7457, 4'b1000}; rom[10] = {14'd14909, 4'b1100};
    rom[11] = {14'd0, 4'b0001};    rom[12] = 18'd0;
    rom[13] = 18'd0;               rom[14] = 18'd0;              rom[15] = 18'd0;
  end
  wire wr17 = we & (r == 5'h17);
  wire [17:0] row = rom[{mode, step}];
  wire ev = cnt == 14'd0;
  wire apply = ~wr17 & (delay == 3'd1);
  wire kick = apply & pend;                     // a mode-1 reset clocks both units
  assign quarter = (ev & nq) | kick;
  assign half = (ev & nh) | kick;
  wire irq_set = ev & ni;
  wire wrap = ev & nw;
  wire restart = res | apply | wrap;
  assign irq = flag;
  wire inhibit_n = (wr17 & d[6]) | (~wr17 & inhibit);
  assign busy = ev | (delay != 3'd0);   // the cycles in which more than the counter changes
  always @(posedge clk) begin
    if (ce) cnt <= ({14{restart}} & 14'd7456) | ({14{~restart & ev}} & row[17:4]) | ({14{~restart & ~ev}} & (cnt - 14'd1));
    if (evt) begin
      step <= ({3{~restart & ev}} & (step + 3'd1)) | ({3{~restart & ~ev}} & step);
      {nq, nh, ni, nw} <= ({4{restart}} & 4'b1000) | ({4{~restart & ev}} & row[3:0]) | ({4{~restart & ~ev}} & {nq, nh, ni, nw});
    end
    if (evt) begin
      flag <= ~res & ((irq_set & ~inhibit_n) | (flag & ~(rd15 | inhibit_n)));
      inhibit <= inhibit_n;
      pend <= (wr17 & d[7]) | (~wr17 & pend);
      mode <= (apply & pend) | (~apply & mode);
      // a write on a get cycle (`phase` 0) takes effect a cycle later than one
      // on a put cycle (nes/model/apu.py, cpu_interrupts_v2/4-irq_and_dma)
      delay <= res ? 3'd0 : wr17 ? (phase ? 3'd2 : 3'd3) : (delay == 3'd0) ? 3'd0 : delay - 3'd1;
    end
  end
endmodule

// The delta modulation channel (nes/model/apu.py `Dmc` is its model, with the
// order of the steps of a cycle: a $4015 write, then the register writes,
// the disable and start delays, the timer and output unit, and last the
// byte the DMA unit fetched). The sample reader asks the DMA unit for a byte
// (`want`, `stop` cancels a request: pulses valid in the `ce` tick) and is
// given it (`got`, `data`); `addr` is the address (bit 15 is always 1).
// The timer runs every CPU cycle (its phase matters when a sample starts);
// everything else changes only on a write, a timer expiry, a delay or a
// fetch (`dev`), so it is one register word on an enable of its own.
// (A reset keeps the sample address and length registers.)
// `we` is a write to $4010-$4013 (with `ce`, `rr` which), `ewe` a write of
// $4015 (with `ce`, `en` its bit 4). The sample address and length registers
// power on as 0 ($C000, 1 byte).
module apu_dmc (input clk, input ce, input res, input phase, input we, input [1:0] rr,
                input [7:0] d, input ewe, input en, input got, input [7:0] data,
                output want, output stop, output [14:0] addr, output [6:0] level, output irq,
                output bytes_nz, output chg);
  reg [8:0] timer;
  // sa: r10 (7:0), r12 (15:8), r13 (23:16), shift (31:24), buffer (39:32), cur (54:40);
  // sb: bytes (11:0), level (18:12), bits (22:19), silence (23), empty (24), irq (25),
  // disable delay (27:26), start delay (29:28)  (words are at most 64 bits)
  reg [54:0] sa;
  reg [29:0] sb;
  reg [8:0] per [0:15];
  initial begin
    per[0] = 9'd427; per[1] = 9'd379; per[2] = 9'd339; per[3] = 9'd319;
    per[4] = 9'd285; per[5] = 9'd253; per[6] = 9'd225; per[7] = 9'd213;
    per[8] = 9'd189; per[9] = 9'd159; per[10] = 9'd141; per[11] = 9'd127;
    per[12] = 9'd105; per[13] = 9'd83; per[14] = 9'd71; per[15] = 9'd53;
  end
  wire [7:0] r10 = sa[7:0], r12 = sa[15:8], r13 = sa[23:16], shift = sa[31:24], buffer = sa[39:32];
  wire [14:0] cur = sa[54:40];
  wire [11:0] bytes = sb[11:0];
  wire [6:0] lvl = sb[18:12];
  wire [3:0] bits = sb[22:19];
  wire silence = sb[23], empty = sb[24], irq0 = sb[25];
  wire [1:0] dd = sb[27:26], sd = sb[29:28];
  wire [3:0] w = {4{we}} & (4'd1 << rr);
  wire even = ~phase;
  // a $4015 write
  wire en_set = ewe & en, en_clr = ewe & ~en;
  wire init_a = en_set & (bytes == 12'd0);
  wire [14:0] cur_a = init_a ? {1'b1, r12, 6'd0} : cur;
  wire [11:0] bytes_a = init_a ? {r13, 4'd1} : bytes;
  wire [1:0] sd_a = init_a ? (even ? 2'd2 : 2'd3) : sd;
  wire [1:0] dd_a = (en_clr & (dd == 2'd0)) ? (even ? 2'd2 : 2'd3) : dd;
  // register writes
  wire [7:0] r10n = w[0] ? d : r10;
  wire [7:0] r12n = w[2] ? d : r12, r13n = w[3] ? d : r13;
  wire irq_en = r10n[7], lp = r10n[6];
  wire irq1 = irq0 & ~ewe & ~(w[0] & ~d[7]);
  wire [6:0] lvl_a = w[1] ? d[6:0] : lvl;
  // the delays
  wire dd_run = dd_a != 2'd0;
  wire [1:0] dd_b = dd_run ? dd_a - 2'd1 : 2'd0;
  wire dis = dd_run & (dd_b == 2'd0);
  wire [11:0] bytes_b = dis ? 12'd0 : bytes_a;
  wire sd_run = sd_a != 2'd0;
  wire [1:0] sd_b = sd_run ? sd_a - 2'd1 : 2'd0;
  wire start_c = sd_run & (sd_b == 2'd0) & empty & (bytes_b != 12'd0);
  // the timer and the output unit
  wire tick = timer == 9'd0;
  wire shifting = tick & ~silence;
  wire [6:0] lvl_d = ~shifting ? lvl_a
                   : shift[0] ? ((lvl_a <= 7'd125) ? lvl_a + 7'd2 : lvl_a)
                              : ((lvl_a >= 7'd2) ? lvl_a - 7'd2 : lvl_a);
  wire wrap = tick & (bits == 4'd1);
  wire reload = wrap & ~empty;
  wire start_d = reload & (sd_b == 2'd0) & (bytes_b != 12'd0);
  wire [7:0] shift_n = reload ? buffer : (shifting ? {1'b0, shift[7:1]} : shift);
  wire [3:0] bits_n = wrap ? 4'd8 : (tick ? bits - 4'd1 : bits);
  wire silence_n = wrap ? empty : silence;
  wire empty_t = reload | empty;
  // the fetched byte
  wire take = got & (bytes_b != 12'd0);
  wire [11:0] bytes_t = take ? bytes_b - 12'd1 : bytes_b;
  wire done = take & (bytes_t == 12'd0);
  wire again = done & lp;
  wire [14:0] cur_t = take ? cur_a + 15'd1 : cur_a;
  wire dev = (ce & (tick | dd_run | sd_run | res)) | we | ewe | got;
  wire [54:0] sa_n = res ? {15'd0, 8'd0, 8'd0, r13, r12, 8'd0}
                         : {again ? {1'b1, r12n, 6'd0} : cur_t, take ? data : buffer, shift_n, r13n, r12n, r10n};
  wire [29:0] sb_n = res ? {2'd0, 2'd0, 1'b0, 1'b1, 1'b1, 4'd8, 7'd0, 12'd0}
                         : {sd_b, dd_b, (done & ~lp & irq_en) | irq1, take ? 1'b0 : empty_t, silence_n,
                            bits_n, lvl_d, again ? {r13n, 4'd1} : bytes_t};
  assign addr = cur;
  assign level = lvl;
  assign irq = irq0;
  assign bytes_nz = bytes != 12'd0;
  assign want = start_c | start_d;
  assign stop = dis;
  assign chg = w[1] | (tick & ~silence) | res;
  always @(posedge clk) begin
    if (ce) timer <= res ? 9'd427 : tick ? per[r10n[3:0]] : timer - 9'd1;
    if (dev) begin sa <= sa_n; sb <= sb_n; end
  end
endmodule

// The mixer: the two lookup tables of the hardware's non-linear DAC,
// scaled so that the full mix is below 64000 (a 16-bit unsigned sample):
// pulse_table[p1 + p2] + tnd_table[3 tri + 2 noise + dmc]. The tnd index
// is an input (3 tri + 2 noise here; the DMC's level joins it in stage C). The sum is a
// register (the speaker's input), written in the cycle after one of the
// channels changed (`upd`), from what the channels show then.
module apu_mix (input clk, input ce, input upd, input [3:0] p1, input [3:0] p2, input [7:0] tnd,
                output reg [15:0] mix);
  reg [15:0] pt [0:31];
  reg [15:0] tt [0:255];
  initial begin
    // pulse_table
    pt[0] = 16'd0;
    pt[1] = 16'd743;
    pt[2] = 16'd1468;
    pt[3] = 16'd2176;
    pt[4] = 16'd2867;
    pt[5] = 16'd3543;
    pt[6] = 16'd4203;
    pt[7] = 16'd4847;
    pt[8] = 16'd5478;
    pt[9] = 16'd6094;
    pt[10] = 16'd6697;
    pt[11] = 16'd7287;
    pt[12] = 16'd7864;
    pt[13] = 16'd8429;
    pt[14] = 16'd8983;
    pt[15] = 16'd9524;
    pt[16] = 16'd10055;
    pt[17] = 16'd10574;
    pt[18] = 16'd11084;
    pt[19] = 16'd11583;
    pt[20] = 16'd12072;
    pt[21] = 16'd12552;
    pt[22] = 16'd13022;
    pt[23] = 16'd13483;
    pt[24] = 16'd13936;
    pt[25] = 16'd14380;
    pt[26] = 16'd14816;
    pt[27] = 16'd15244;
    pt[28] = 16'd15664;
    pt[29] = 16'd16076;
    pt[30] = 16'd16481;
    // tnd_table
    tt[0] = 16'd0;
    tt[1] = 16'd429;
    tt[2] = 16'd854;
    tt[3] = 16'd1276;
    tt[4] = 16'd1694;
    tt[5] = 16'd2109;
    tt[6] = 16'd2521;
    tt[7] = 16'd2930;
    tt[8] = 16'd3335;
    tt[9] = 16'd3737;
    tt[10] = 16'd4136;
    tt[11] = 16'd4531;
    tt[12] = 16'd4924;
    tt[13] = 16'd5313;
    tt[14] = 16'd5700;
    tt[15] = 16'd6083;
    tt[16] = 16'd6464;
    tt[17] = 16'd6841;
    tt[18] = 16'd7216;
    tt[19] = 16'd7588;
    tt[20] = 16'd7957;
    tt[21] = 16'd8323;
    tt[22] = 16'd8687;
    tt[23] = 16'd9047;
    tt[24] = 16'd9405;
    tt[25] = 16'd9761;
    tt[26] = 16'd10114;
    tt[27] = 16'd10464;
    tt[28] = 16'd10811;
    tt[29] = 16'd11156;
    tt[30] = 16'd11499;
    tt[31] = 16'd11839;
    tt[32] = 16'd12176;
    tt[33] = 16'd12511;
    tt[34] = 16'd12844;
    tt[35] = 16'd13174;
    tt[36] = 16'd13502;
    tt[37] = 16'd13827;
    tt[38] = 16'd14151;
    tt[39] = 16'd14472;
    tt[40] = 16'd14790;
    tt[41] = 16'd15107;
    tt[42] = 16'd15421;
    tt[43] = 16'd15733;
    tt[44] = 16'd16043;
    tt[45] = 16'd16351;
    tt[46] = 16'd16656;
    tt[47] = 16'd16960;
    tt[48] = 16'd17261;
    tt[49] = 16'd17560;
    tt[50] = 16'd17858;
    tt[51] = 16'd18153;
    tt[52] = 16'd18446;
    tt[53] = 16'd18737;
    tt[54] = 16'd19027;
    tt[55] = 16'd19314;
    tt[56] = 16'd19599;
    tt[57] = 16'd19883;
    tt[58] = 16'd20165;
    tt[59] = 16'd20445;
    tt[60] = 16'd20723;
    tt[61] = 16'd20999;
    tt[62] = 16'd21273;
    tt[63] = 16'd21546;
    tt[64] = 16'd21816;
    tt[65] = 16'd22085;
    tt[66] = 16'd22353;
    tt[67] = 16'd22618;
    tt[68] = 16'd22882;
    tt[69] = 16'd23144;
    tt[70] = 16'd23405;
    tt[71] = 16'd23663;
    tt[72] = 16'd23921;
    tt[73] = 16'd24176;
    tt[74] = 16'd24430;
    tt[75] = 16'd24682;
    tt[76] = 16'd24933;
    tt[77] = 16'd25182;
    tt[78] = 16'd25430;
    tt[79] = 16'd25676;
    tt[80] = 16'd25921;
    tt[81] = 16'd26164;
    tt[82] = 16'd26405;
    tt[83] = 16'd26645;
    tt[84] = 16'd26884;
    tt[85] = 16'd27121;
    tt[86] = 16'd27357;
    tt[87] = 16'd27591;
    tt[88] = 16'd27824;
    tt[89] = 16'd28056;
    tt[90] = 16'd28286;
    tt[91] = 16'd28515;
    tt[92] = 16'd28742;
    tt[93] = 16'd28968;
    tt[94] = 16'd29193;
    tt[95] = 16'd29416;
    tt[96] = 16'd29638;
    tt[97] = 16'd29859;
    tt[98] = 16'd30078;
    tt[99] = 16'd30296;
    tt[100] = 16'd30513;
    tt[101] = 16'd30729;
    tt[102] = 16'd30943;
    tt[103] = 16'd31156;
    tt[104] = 16'd31368;
    tt[105] = 16'd31579;
    tt[106] = 16'd31788;
    tt[107] = 16'd31997;
    tt[108] = 16'd32204;
    tt[109] = 16'd32410;
    tt[110] = 16'd32614;
    tt[111] = 16'd32818;
    tt[112] = 16'd33021;
    tt[113] = 16'd33222;
    tt[114] = 16'd33422;
    tt[115] = 16'd33621;
    tt[116] = 16'd33819;
    tt[117] = 16'd34016;
    tt[118] = 16'd34212;
    tt[119] = 16'd34406;
    tt[120] = 16'd34600;
    tt[121] = 16'd34793;
    tt[122] = 16'd34984;
    tt[123] = 16'd35175;
    tt[124] = 16'd35364;
    tt[125] = 16'd35552;
    tt[126] = 16'd35740;
    tt[127] = 16'd35926;
    tt[128] = 16'd36112;
    tt[129] = 16'd36296;
    tt[130] = 16'd36479;
    tt[131] = 16'd36662;
    tt[132] = 16'd36843;
    tt[133] = 16'd37024;
    tt[134] = 16'd37203;
    tt[135] = 16'd37382;
    tt[136] = 16'd37559;
    tt[137] = 16'd37736;
    tt[138] = 16'd37912;
    tt[139] = 16'd38086;
    tt[140] = 16'd38260;
    tt[141] = 16'd38433;
    tt[142] = 16'd38606;
    tt[143] = 16'd38777;
    tt[144] = 16'd38947;
    tt[145] = 16'd39117;
    tt[146] = 16'd39285;
    tt[147] = 16'd39453;
    tt[148] = 16'd39620;
    tt[149] = 16'd39786;
    tt[150] = 16'd39951;
    tt[151] = 16'd40115;
    tt[152] = 16'd40279;
    tt[153] = 16'd40442;
    tt[154] = 16'd40603;
    tt[155] = 16'd40764;
    tt[156] = 16'd40925;
    tt[157] = 16'd41084;
    tt[158] = 16'd41243;
    tt[159] = 16'd41401;
    tt[160] = 16'd41558;
    tt[161] = 16'd41714;
    tt[162] = 16'd41870;
    tt[163] = 16'd42024;
    tt[164] = 16'd42178;
    tt[165] = 16'd42332;
    tt[166] = 16'd42484;
    tt[167] = 16'd42636;
    tt[168] = 16'd42787;
    tt[169] = 16'd42937;
    tt[170] = 16'd43087;
    tt[171] = 16'd43236;
    tt[172] = 16'd43384;
    tt[173] = 16'd43531;
    tt[174] = 16'd43678;
    tt[175] = 16'd43824;
    tt[176] = 16'd43969;
    tt[177] = 16'd44114;
    tt[178] = 16'd44258;
    tt[179] = 16'd44401;
    tt[180] = 16'd44543;
    tt[181] = 16'd44685;
    tt[182] = 16'd44827;
    tt[183] = 16'd44967;
    tt[184] = 16'd45107;
    tt[185] = 16'd45246;
    tt[186] = 16'd45385;
    tt[187] = 16'd45523;
    tt[188] = 16'd45660;
    tt[189] = 16'd45797;
    tt[190] = 16'd45933;
    tt[191] = 16'd46068;
    tt[192] = 16'd46203;
    tt[193] = 16'd46337;
    tt[194] = 16'd46471;
    tt[195] = 16'd46604;
    tt[196] = 16'd46736;
    tt[197] = 16'd46868;
    tt[198] = 16'd46999;
    tt[199] = 16'd47130;
    tt[200] = 16'd47260;
    tt[201] = 16'd47389;
    tt[202] = 16'd47518;
  end
  wire [4:0] pn = {1'b0, p1} + {1'b0, p2};
  always @(posedge clk) if (ce & upd) mix <= pt[pn] + tt[tnd];
endmodule

// The APU. `rd` is the $4015 value (bit 5, the open bus, is 0 here) and
// `rd15` says the bus address is a read of it, so the console can select it.
module apu_ref (input clk, input ce, input res, input [15:0] a, input rw, input [7:0] d,
                input int15, input dmc_got, input [7:0] dmc_data,
                output [7:0] rd, output rd15, output irq_n, output [15:0] mix,
                output phase_o, output dmc_want, output dmc_stop, output [14:0] dmc_addr);
  wire sel = a[15:5] == 11'h200;                        // $4000-$401F
  wire [4:0] r = a[4:0];
  wire we = ce & sel & ~rw;                             // a register write in this cycle
  assign rd15 = sel & rw & (r == 5'h15);
  wire q, h, irq, chg1, chg2, chgt, chgn, chgd, busy, dirq, dnz;
  wire [6:0] dlevel;
  wire [3:0] o1, o2, ot, on, nz, halt;
  reg phase, upd;
  always @(posedge clk) if (ce) begin
    phase <= ~phase;
    upd <= chg1 | chg2 | chgt | chgn | chgd;
  end
  wire common = q | h | res | (we & (r == 5'h15));
  // One enable for every register that changes only on events (the frame
  // counter's steps and $4017 delay, the channels' sequencers, envelopes and
  // sweeps, the length counters): it is 0 in nearly every cycle, so they are
  // one region of the compiled code, run only when it is 1.
  wire evt = (ce & (busy | res)) | we | (ce & (rd15 | int15));
  apu_frame frame (.clk(clk), .ce(ce), .evt(evt), .res(res), .phase(phase), .we(we), .r(r), .d(d),
                   .rd15(ce & (rd15 | int15)), .quarter(q), .half(h), .irq(irq), .busy(busy));
  apu_pulse p1 (.clk(clk), .ce(ce), .evt(evt), .ones(1'b1), .phase(phase), .quarter(q), .half(h),
                .we(we & (r[4:2] == 3'd0)), .rr(r[1:0]), .d(d), .common(common), .nz(nz[0]),
                .halt(halt[0]), .out(o1), .chg(chg1));
  apu_pulse p2 (.clk(clk), .ce(ce), .evt(evt), .ones(1'b0), .phase(phase), .quarter(q), .half(h),
                .we(we & (r[4:2] == 3'd1)), .rr(r[1:0]), .d(d), .common(common), .nz(nz[1]),
                .halt(halt[1]), .out(o2), .chg(chg2));
  apu_tri trich (.clk(clk), .ce(ce), .evt(evt), .res(res), .quarter(q), .we(we & (r[4:2] == 3'd2)),
               .rr(r[1:0]), .d(d), .nz(nz[2]), .out(ot), .chg(chgt));
  apu_noise noisech (.clk(clk), .ce(ce), .evt(evt), .res(res), .phase(phase), .quarter(q), .half(h),
                   .we(we & (r[4:2] == 3'd3)), .rr(r[1:0]), .d(d), .common(common), .nz(nz[3]),
                   .loop(halt[3]), .out(on), .chg(chgn));
  // The four length counters; the triangle's and noise channel's halt flags
  // are $4008 bit 7 and $400C bit 5.
  apu_lens lens (.clk(clk), .ce(ce), .evt(evt), .res(res), .half(h), .we(we), .r(r), .d(d), .nz(nz),
                 .halt(halt));
  apu_dmc dmc (.clk(clk), .ce(ce), .res(res), .phase(phase), .we(we & (r[4:2] == 3'd4)),
               .rr(r[1:0]), .d(d), .ewe(we & (r == 5'h15)), .en(d[4]), .got(dmc_got), .data(dmc_data),
               .want(dmc_want), .stop(dmc_stop), .addr(dmc_addr), .level(dlevel), .irq(dirq),
               .bytes_nz(dnz), .chg(chgd));
  apu_mix mixer (.clk(clk), .ce(ce), .upd(upd), .p1(o1), .p2(o2),
                 .tnd({3'd0, ot, 1'b0} + {4'd0, ot} + {3'd0, on, 1'b0} + {1'd0, dlevel}), .mix(mix));
  assign rd = {dirq, irq, 1'b0, dnz, nz};
  assign irq_n = ~(irq | dirq);
  assign phase_o = phase;
endmodule
