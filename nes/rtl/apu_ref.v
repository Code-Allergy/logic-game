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

// One length counter: the 32-entry table, the halt flag, the enable bit
// ($4015) and the 8-bit counter. A reload is lost in the cycle the
// half-frame clock changed the counter; a halt write takes effect after it.
module apu_len (input clk, input ce, input res, input half, input load, input [4:0] idx,
                input halt_we, input halt_d, input en_we, input en_d,
                output nz, output halt);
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
  reg [7:0] count;
  reg halt_q, en;
  assign nz = count != 8'd0;
  assign halt = halt_q;
  wire clocked = half & nz & ~halt_q;
  wire [7:0] c1 = clocked ? count - 8'd1 : count;
  wire [7:0] c2 = (load & en & ~clocked) ? tbl[idx] : c1;
  wire [7:0] c3 = (en_we & ~en_d) ? 8'd0 : c2;
  always @(posedge clk) if (ce) begin
    count <= res ? 8'd0 : c3;
    en <= res ? 1'b0 : en_we ? en_d : en;
    if (halt_we) halt_q <= halt_d;
  end
endmodule

// A pulse channel's envelope (quarter-frame clock): the decay counter and
// its divider; `start` is the $4003 write, `loop` the length halt flag.
module apu_env (input clk, input ce, input quarter, input start, input loop, input cnst,
                input [3:0] vol, output [3:0] out);
  reg [3:0] div, decay;
  reg pending;
  wire zero = div == 4'd0;
  assign out = cnst ? vol : decay;
  always @(posedge clk) if (ce) begin
    pending <= start ? 1'b1 : quarter ? 1'b0 : pending;
    if (quarter) begin
      div <= (pending | zero) ? vol : div - 4'd1;
      decay <= pending ? 4'd15 : (zero & (decay != 4'd0)) ? decay - 4'd1
             : (zero & loop) ? 4'd15 : decay;
    end
  end
endmodule

// A pulse channel's sweep unit (half-frame clock), writes of its register
// ($4001 / $4005) included. `period` is the channel's timer period; the
// unit gives the period the sweep leaves it with (`next`, the current one
// unless the sweep applies) and whether it mutes the channel. `ones`: pulse 1
// negates by ones' complement, pulse 2 by two's.
module apu_sweep (input clk, input ce, input half, input w1, input [7:0] d, input ones,
                  input [10:0] period, output [10:0] next, output muted);
  reg en, neg, reload;
  reg [2:0] speriod, shift, div;
  wire [10:0] delta = period >> shift;
  wire [11:0] target = neg ? {1'b0, period} - {1'b0, delta} - {11'd0, ones}
                           : {1'b0, period} + {1'b0, delta};
  assign muted = (period < 11'd8) | (~neg & target[11]);
  wire zero = div == 3'd0;
  assign next = (half & zero & en & (shift != 3'd0) & ~muted) ? target[10:0] : period;
  always @(posedge clk) if (ce) begin
    if (w1) begin en <= d[7]; speriod <= d[6:4]; neg <= d[3]; shift <= d[2:0]; end
    reload <= w1 ? 1'b1 : (half & (zero | reload)) ? 1'b0 : reload;
    if (half) div <= (zero | reload) ? speriod : div - 3'd1;
  end
endmodule

// A pulse channel: envelope, sweep, the timer on the APU cycle, the duty
// sequencer and its length counter. `w0`-`w3` are writes of its four
// registers, `d` their data.
module apu_pulse (input clk, input ce, input res, input ones, input phase, input quarter,
                  input half, input w0, input w1, input w2, input w3, input [7:0] d,
                  input en_we, input en_d, output [3:0] out, output nz);
  reg [1:0] duty;
  reg cnst;
  reg [3:0] vol;
  reg [2:0] step;
  reg [10:0] period, timer;
  wire halt, muted;
  wire [10:0] period_s;
  wire [3:0] volume;
  apu_len len (.clk(clk), .ce(ce), .res(res), .half(half), .load(w3), .idx(d[7:3]),
               .halt_we(w0), .halt_d(d[5]), .en_we(en_we), .en_d(en_d), .nz(nz), .halt(halt));
  apu_sweep sweep (.clk(clk), .ce(ce), .half(half), .w1(w1), .d(d), .ones(ones), .period(period),
                   .next(period_s), .muted(muted));
  apu_env env (.clk(clk), .ce(ce), .quarter(quarter), .start(w3), .loop(halt), .cnst(cnst),
               .vol(vol), .out(volume));
  // Duty sequencer: the output bit of {duty, step} (the step counts down).
  reg seq;
  always @* case (duty)
    2'd0: seq = step == 3'd7;
    2'd1: seq = step >= 3'd6;
    2'd2: seq = step >= 3'd4;
    default: seq = step <= 3'd5;
  endcase
  assign out = (seq & nz & ~muted) ? volume : 4'd0;
  wire tick = phase & (timer == 11'd0);
  always @(posedge clk) if (ce) begin
    if (w0) begin duty <= d[7:6]; cnst <= d[4]; vol <= d[3:0]; end
    period <= {w3 ? d[2:0] : period_s[10:8], w2 ? d : period_s[7:0]};
    if (phase) timer <= (timer == 11'd0) ? period : timer - 11'd1;
    step <= w3 ? 3'd0 : tick ? step - 3'd1 : step;
  end
endmodule

// The frame counter: the sequencer's cycle counter, the clocks it gives the
// channels, the IRQ flag, and the delayed effect of a $4017 write.
module apu_frame (input clk, input ce, input res, input phase, input wr17, input [7:0] d,
                  input rd15, output quarter, output half, output irq);
  reg [15:0] fc;
  reg mode, inhibit, flag, pend;
  reg [2:0] delay;
  wire [15:0] n = fc + 16'd1;
  wire s1 = n == 16'd7457, s2 = n == 16'd14913, s3 = n == 16'd22371;
  wire s4 = n == 16'd29829, s5 = n == 16'd37281;
  wire i1 = n == 16'd29828, i3 = n == 16'd29830;
  wire apply = ~wr17 & (delay == 3'd1);
  wire kick = apply & pend;                     // a mode-1 reset clocks both units
  assign half = (mode ? (s2 | s5) : (s2 | s4)) | kick;
  assign quarter = (mode ? (s1 | s2 | s3 | s5) : (s1 | s2 | s3 | s4)) | kick;
  wire irq_set = ~mode & (i1 | s4 | i3);
  wire wrap = mode ? n == 16'd37282 : i3;
  wire inhibit_n = wr17 ? d[6] : inhibit;
  assign irq = flag;
  always @(posedge clk) if (ce) begin
    fc <= (res | apply | wrap) ? 16'd0 : n;
    delay <= res ? 3'd0 : wr17 ? (phase ? 3'd3 : 3'd2) : (delay == 3'd0) ? 3'd0 : delay - 3'd1;
    if (wr17) pend <= d[7];
    if (apply) mode <= pend;
    inhibit <= inhibit_n;
    flag <= res ? 1'b0 : (irq_set & ~inhibit_n) ? 1'b1 : (rd15 | inhibit_n) ? 1'b0 : flag;
  end
endmodule

// The mixer: the two lookup tables of the hardware's non-linear DAC,
// scaled so that the full mix is below 64000 (a 16-bit unsigned sample):
// pulse_table[p1 + p2] + tnd_table[3 tri + 2 noise + dmc]. The tnd index
// is an input for stages B and C; stage A ties it to 0.
module apu_mix (input [3:0] p1, input [3:0] p2, input [7:0] tnd, output [15:0] mix);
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
  assign mix = pt[pn] + tt[tnd];
endmodule

// The APU. `rd` is the $4015 value (bit 5, the open bus, is 0 here) and
// `rd15` says the bus address is a read of it, so the console can select it.
module apu_ref (input clk, input ce, input res, input [15:0] a, input rw, input [7:0] d,
                output [7:0] rd, output rd15, output irq_n, output [15:0] mix);
  wire sel = a[15:5] == 11'h200;                        // $4000-$401F
  wire wr = sel & ~rw;
  wire [4:0] r = a[4:0];
  wire q, h, irq, nz1, nz2, nzt, nzn;
  wire [3:0] o1, o2;
  reg phase;
  always @(posedge clk) if (ce) phase <= ~phase;
  assign rd15 = sel & rw & (r == 5'h15);
  wire w15 = wr & (r == 5'h15);
  apu_frame frame (.clk(clk), .ce(ce), .res(res), .phase(phase), .wr17(wr & (r == 5'h17)), .d(d),
                   .rd15(rd15), .quarter(q), .half(h), .irq(irq));
  apu_pulse p1 (.clk(clk), .ce(ce), .res(res), .ones(1'b1), .phase(phase), .quarter(q), .half(h),
                .w0(wr & (r == 5'h00)), .w1(wr & (r == 5'h01)), .w2(wr & (r == 5'h02)),
                .w3(wr & (r == 5'h03)), .d(d), .en_we(w15), .en_d(d[0]), .out(o1), .nz(nz1));
  apu_pulse p2 (.clk(clk), .ce(ce), .res(res), .ones(1'b0), .phase(phase), .quarter(q), .half(h),
                .w0(wr & (r == 5'h04)), .w1(wr & (r == 5'h05)), .w2(wr & (r == 5'h06)),
                .w3(wr & (r == 5'h07)), .d(d), .en_we(w15), .en_d(d[1]), .out(o2), .nz(nz2));
  // The triangle's and the noise channel's length counters (their
  // channels are stage B); the halt flags are $4008 bit 7 and $400C bit 5.
  wire halt_t, halt_n;
  apu_len len_tri (.clk(clk), .ce(ce), .res(res), .half(h), .load(wr & (r == 5'h0B)), .idx(d[7:3]),
                   .halt_we(wr & (r == 5'h08)), .halt_d(d[7]), .en_we(w15), .en_d(d[2]),
                   .nz(nzt), .halt(halt_t));
  apu_len len_noise (.clk(clk), .ce(ce), .res(res), .half(h), .load(wr & (r == 5'h0F)), .idx(d[7:3]),
                     .halt_we(wr & (r == 5'h0C)), .halt_d(d[5]), .en_we(w15), .en_d(d[3]),
                     .nz(nzn), .halt(halt_n));
  apu_mix mixer (.p1(o1), .p2(o2), .tnd(8'd0), .mix(mix));
  assign rd = {1'b0, irq, 2'b00, nzn, nzt, nz2, nz1};
  assign irq_n = ~irq;
endmodule
