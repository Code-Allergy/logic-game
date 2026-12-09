// The Game Boy's sound (DMG): four channels, the frame sequencer's
// events, NR50/NR51/NR52 and the wave RAM. `gb/model/apu.py` is the same
// thing in Python, line for line, and what the RTL is checked against
// (gb/gen/apu_tests.py); docs/audio.md has the design.
//
// Everything changes on `ce` (the last dot of an M-cycle) except the wave
// channel, which steps every two dots: once in the middle of the M-cycle
// (`half`, a clock enable of its own, two dots after `ce`) and once on `ce`.
// Each channel is a module whose clocked block runs in the order the model
// does: the frame sequencer's events and the channel's own timer first,
// then the CPU's write (blocking assignments, so the order is the code's).
//
// A DAC is 4 bits, 0..15 (digital) = -1..+1 (analog): a channel whose DAC
// is on contributes 2 * level - 15, in 1/15 units; one whose DAC is off,
// nothing.

// Pulse channel 1 (with the sweep) and 2 (`has_sweep` 0).
module gb_pulse (input clk, input ce, input power, input has_sweep,
                 input len_clk, input env_clk, input sw_clk, input next_odd,
                 input [7:0] d, input w0, input w1, input w2, input w3, input w4,
                 output reg [6:0] nr0, output reg [7:0] nr1, output reg [7:0] nr2,
                 output reg [7:0] nr3, output reg [7:0] nr4, output reg on,
                 output [3:0] lvl, output dac_on);
  reg [6:0] length;
  reg [11:0] timer;
  reg [2:0] pos;
  reg [3:0] vol;
  reg [3:0] env_timer;
  reg [10:0] shadow;
  reg [3:0] sw_timer;
  reg sw_on, neg_used, was_len, was_on, was_neg;
  reg [11:0] sw_new, sw_delta;
  reg [7:0] pat;
  wire [10:0] freq = {nr4[2:0], nr3};
  assign dac_on = nr2[7:3] != 5'd0;
  always @* case (nr1[7:6])
    2'd0: pat = 8'b00000001;
    2'd1: pat = 8'b10000001;
    2'd2: pat = 8'b10000111;
    default: pat = 8'b01111110;
  endcase
  assign lvl = (on & pat[3'd7 - pos]) ? vol : 4'd0;
  task sweep_calc;
    begin
      sw_delta = {1'b0, shadow} >> nr0[2:0];
      if (nr0[3]) begin neg_used = 1'b1; sw_new = {1'b0, shadow} - sw_delta; end
      else sw_new = {1'b0, shadow} + sw_delta;
      if (sw_new > 12'd2047) on = 1'b0;
    end
  endtask
  always @(posedge clk) if (ce) begin
    if (~power) begin
      nr0 = 7'd0; nr1 = 8'd0; nr2 = 8'd0; nr3 = 8'd0; nr4 = 8'd0; on = 1'b0;
      timer = 12'd0; pos = 3'd0; vol = 4'd0; env_timer = 4'd0; shadow = 11'd0;
      sw_timer = 4'd0; sw_on = 1'b0; neg_used = 1'b0;
      if (w1) length = 7'd64 - {1'b0, d[5:0]};                 // the DMG takes lengths while off
    end else begin
      // The frame sequencer's events.
      if (len_clk & nr4[6] & (length != 7'd0)) begin
        length = length - 7'd1;
        if (length == 7'd0) on = 1'b0;
      end
      if (sw_clk & has_sweep & sw_on) begin
        sw_timer = sw_timer - 4'd1;
        if (sw_timer == 4'd0) begin
          sw_timer = (nr0[6:4] != 3'd0) ? {1'b0, nr0[6:4]} : 4'd8;
          if (nr0[6:4] != 3'd0) begin
            sweep_calc;
            if (sw_new <= 12'd2047 && nr0[2:0] != 3'd0) begin
              shadow = sw_new[10:0]; nr3 = sw_new[7:0]; nr4[2:0] = sw_new[10:8];
              sweep_calc;
            end
          end
        end
      end
      if (env_clk & on & (nr2[2:0] != 3'd0)) begin
        env_timer = env_timer - 4'd1;
        if (env_timer == 4'd0) begin
          env_timer = {1'b0, nr2[2:0]};
          if (nr2[3] & (vol != 4'd15)) vol = vol + 4'd1;
          else if (~nr2[3] & (vol != 4'd0)) vol = vol - 4'd1;
        end
      end
      // The timer.
      if (on) begin
        timer = timer - 12'd1;
        if (timer == 12'd0) begin timer = 12'd2048 - {1'b0, freq}; pos = pos + 3'd1; end
      end
      // The CPU's write.
      if (w0) begin
        was_neg = nr0[3]; nr0 = d[6:0];
        if (neg_used & was_neg & ~d[3]) on = 1'b0;
      end
      if (w1) begin nr1 = d; length = 7'd64 - {1'b0, d[5:0]}; end
      if (w2) begin nr2 = d; if (d[7:3] == 5'd0) on = 1'b0; end
      if (w3) nr3 = d;
      if (w4) begin
        was_len = nr4[6];
        nr4 = {1'b0, d[6], 3'd0, d[2:0]};
        if (~was_len & d[6] & next_odd & (length != 7'd0)) begin
          length = length - 7'd1;
          if (length == 7'd0 & ~d[7]) on = 1'b0;
        end
        if (d[7]) begin
          if (length == 7'd0) begin
            length = 7'd64;
            if (d[6] & next_odd) length = 7'd63;
          end
          was_on = on;
          on = dac_on;
          timer = 12'd2048 - {1'b0, nr4[2:0], nr3};
          if (~was_on) pos = 3'd0;
          vol = nr2[7:4];
          env_timer = (nr2[2:0] != 3'd0) ? {1'b0, nr2[2:0]} : 4'd8;
          if (has_sweep) begin
            shadow = {nr4[2:0], nr3};
            sw_timer = (nr0[6:4] != 3'd0) ? {1'b0, nr0[6:4]} : 4'd8;
            sw_on = (nr0[6:4] != 3'd0) | (nr0[2:0] != 3'd0);
            neg_used = 1'b0;
            if (nr0[2:0] != 3'd0) sweep_calc;
          end
        end
      end
    end
  end
endmodule

// The wave channel: 32 four-bit samples in 16 bytes of wave RAM, stepped
// every two dots (`half`: the middle of the M-cycle, and `ce`).
module gb_wave (input clk, input ce, input half, input power,
                input len_clk, input next_odd,
                input [7:0] d, input w0, input w1, input w2, input w3, input w4,
                input ram_we, input [3:0] ram_a,
                output reg [7:0] nr0, output reg [7:0] nr1, output reg [7:0] nr2,
                output reg [7:0] nr3, output reg [7:0] nr4, output reg on,
                output [3:0] lvl, output dac_on, output [7:0] ram_q);
  reg [8:0] length;
  reg [11:0] timer;
  reg [4:0] pos;
  reg [3:0] buf_;
  reg just_read, was_len;
  reg [4:0] ci;
  // The 16 bytes of wave RAM.
  reg [7:0] b0, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, b14, b15;
  wire [10:0] freq = {nr4[2:0], nr3};
  assign dac_on = nr0[7];
  assign lvl = (on & (nr2[6:5] != 2'd0)) ? (buf_ >> (nr2[6:5] - 2'd1)) : 4'd0;
  // One read port: while the channel plays, the byte its next step reads,
  // and the CPU sees it only on the step that reads it ($FF otherwise);
  // when it is off, the byte the CPU asks for.
  wire will_read = on & (timer == 12'd1);
  wire [4:0] next_pos = pos + 5'd1;
  wire [3:0] ra = on ? next_pos[4:1] : ram_a;
  reg [7:0] rbyte;
  always @* case (ra)
    4'd0: rbyte = b0;   4'd1: rbyte = b1;   4'd2: rbyte = b2;   4'd3: rbyte = b3;
    4'd4: rbyte = b4;   4'd5: rbyte = b5;   4'd6: rbyte = b6;   4'd7: rbyte = b7;
    4'd8: rbyte = b8;   4'd9: rbyte = b9;   4'd10: rbyte = b10; 4'd11: rbyte = b11;
    4'd12: rbyte = b12; 4'd13: rbyte = b13; 4'd14: rbyte = b14; default: rbyte = b15;
  endcase
  assign ram_q = (~on | will_read) ? rbyte : 8'hFF;
  always @(posedge clk) if (ce | half) begin
    if (~power) begin
      if (ce) begin
        nr0 = 8'd0; nr1 = 8'd0; nr2 = 8'd0; nr3 = 8'd0; nr4 = 8'd0; on = 1'b0;
        timer = 12'd0; pos = 5'd0; buf_ = 4'd0; just_read = 1'b0;
        if (w1) length = 9'd256 - {1'b0, d};
      end
    end else begin
      just_read = 1'b0;
      if (on) begin
        timer = timer - 12'd1;
        if (timer == 12'd0) begin
          timer = 12'd2048 - {1'b0, freq};
          pos = next_pos;
          buf_ = pos[0] ? rbyte[3:0] : rbyte[7:4];
          just_read = 1'b1;
        end
      end
      if (ce) begin
        if (len_clk & nr4[6] & (length != 9'd0)) begin
          length = length - 9'd1;
          if (length == 9'd0) on = 1'b0;
        end
        if (w0) begin nr0 = {d[7], 7'd0}; if (~d[7]) on = 1'b0; end
        if (w1) begin nr1 = d; length = 9'd256 - {1'b0, d}; end
        if (w2) nr2 = {1'b0, d[6:5], 5'd0};
        if (w3) nr3 = d;
        if (w4) begin
          was_len = nr4[6];
          nr4 = {1'b0, d[6], 3'd0, d[2:0]};
          if (~was_len & d[6] & next_odd & (length != 9'd0)) begin
            length = length - 9'd1;
            if (length == 9'd0 & ~d[7]) on = 1'b0;
          end
          if (d[7]) begin
            if (on & (timer == 12'd1)) begin
              // The DMG's retrigger bug, when the next half cycle would
              // read a sample: the byte it reads (`rbyte`), or the four
              // bytes around it, overwrite the first ones.
              ci = pos + 5'd1;                         // the byte index is ci[4:1]
              if (ci[4:3] == 2'd0) case (ci[2:1])
                2'd1: b0 = b1;
                2'd2: b0 = b2;
                2'd3: b0 = b3;
                default: b0 = b0;
              endcase else case (ci[4:3])
                2'd1: begin b0 = b4;  b1 = b5;  b2 = b6;  b3 = b7;  end
                2'd2: begin b0 = b8;  b1 = b9;  b2 = b10; b3 = b11; end
                default: begin b0 = b12; b1 = b13; b2 = b14; b3 = b15; end
              endcase
            end
            if (length == 9'd0) begin
              length = 9'd256;
              if (d[6] & next_odd) length = 9'd255;
            end
            on = dac_on;
            timer = 12'd2048 - {1'b0, nr4[2:0], nr3} + 12'd3;
            pos = 5'd0;
          end
        end
      end
    end
    // Wave RAM, written by the CPU: the byte asked for while off, the byte
    // the channel has just read while it plays (nowhere on the other steps).
    if (ce & ram_we & (~on | just_read)) case (on ? pos[4:1] : ram_a)
      4'd0: b0 = d;   4'd1: b1 = d;   4'd2: b2 = d;   4'd3: b3 = d;
      4'd4: b4 = d;   4'd5: b5 = d;   4'd6: b6 = d;   4'd7: b7 = d;
      4'd8: b8 = d;   4'd9: b9 = d;   4'd10: b10 = d; 4'd11: b11 = d;
      4'd12: b12 = d; 4'd13: b13 = d; 4'd14: b14 = d; default: b15 = d;
    endcase
  end
endmodule

// The noise channel: a 15-bit LFSR, 7 bits wide in its short mode.
module gb_noise (input clk, input ce, input power,
                 input len_clk, input env_clk, input next_odd,
                 input [7:0] d, input w1, input w2, input w3, input w4,
                 output reg [7:0] nr2, output reg [7:0] nr3, output reg [7:0] nr4,
                 output reg on, output [3:0] lvl, output dac_on);
  reg [6:0] length;
  reg [19:0] timer;
  reg [14:0] lfsr;
  reg [3:0] vol;
  reg [3:0] env_timer;
  reg was_len, x;
  reg [4:0] div;
  wire dac = nr2[7:3] != 5'd0;
  assign dac_on = dac;
  assign lvl = (on & ~lfsr[0]) ? vol : 4'd0;
  function [4:0] divisor(input [2:0] r);
    case (r)
      3'd0: divisor = 5'd2;
      3'd1: divisor = 5'd4;
      3'd2: divisor = 5'd8;
      3'd3: divisor = 5'd12;
      3'd4: divisor = 5'd16;
      3'd5: divisor = 5'd20;
      3'd6: divisor = 5'd24;
      default: divisor = 5'd28;
    endcase
  endfunction
  wire [19:0] period = {15'd0, divisor(nr3[2:0])} << nr3[7:4];
  always @(posedge clk) if (ce) begin
    if (~power) begin
      nr2 = 8'd0; nr3 = 8'd0; nr4 = 8'd0; on = 1'b0;
      timer = 20'd0; lfsr = 15'h7FFF; vol = 4'd0; env_timer = 4'd0;
      if (w1) length = 7'd64 - {1'b0, d[5:0]};
    end else begin
      if (len_clk & nr4[6] & (length != 7'd0)) begin
        length = length - 7'd1;
        if (length == 7'd0) on = 1'b0;
      end
      if (env_clk & on & (nr2[2:0] != 3'd0)) begin
        env_timer = env_timer - 4'd1;
        if (env_timer == 4'd0) begin
          env_timer = {1'b0, nr2[2:0]};
          if (nr2[3] & (vol != 4'd15)) vol = vol + 4'd1;
          else if (~nr2[3] & (vol != 4'd0)) vol = vol - 4'd1;
        end
      end
      if (on) begin
        timer = timer - 20'd1;
        if (timer == 20'd0) begin
          timer = period;
          if (nr3[7:4] < 4'd14) begin
            x = lfsr[0] ^ lfsr[1];
            lfsr = {x, lfsr[14:1]};
            if (nr3[3]) lfsr[6] = x;
          end
        end
      end
      if (w1) length = 7'd64 - {1'b0, d[5:0]};
      if (w2) begin nr2 = d; if (d[7:3] == 5'd0) on = 1'b0; end
      if (w3) nr3 = d;
      if (w4) begin
        was_len = nr4[6];
        nr4 = {1'b0, d[6], 6'd0};
        if (~was_len & d[6] & next_odd & (length != 7'd0)) begin
          length = length - 7'd1;
          if (length == 7'd0 & ~d[7]) on = 1'b0;
        end
        if (d[7]) begin
          if (length == 7'd0) begin
            length = 7'd64;
            if (d[6] & next_odd) length = 7'd63;
          end
          on = dac;
          timer = period;
          lfsr = 15'h7FFF;
          vol = nr2[7:4];
          env_timer = (nr2[2:0] != 3'd0) ? {1'b0, nr2[2:0]} : 4'd8;
        end
      end
    end
  end
endmodule

// The sound: registers $FF10-$FF3F. `we` is a CPU write on `ce` to one
// of them (`a` is the low byte of the address), `fs_edge` the falling edge
// of DIV's bit 4 (512 Hz: the frame sequencer's clock).
module gb_apu (input clk, input ce, input half, input res, input [7:0] a, input [7:0] d, input we,
               input fs_edge, output reg [7:0] q,
               output signed [9:0] left, output signed [9:0] right);
  reg power;
  reg [2:0] fs;
  reg [7:0] nr50, nr51;
  wire w50 = we & (a == 8'h24);
  wire w51 = we & (a == 8'h25);
  wire w52 = we & (a == 8'h26);
  wire pw_n = w52 ? d[7] : power;
  wire step = power & fs_edge;
  // The step after this one (a write sees the frame sequencer's clock of
  // its own M-cycle already done).
  wire next_odd = fs[0] ^ step;
  wire len_clk = step & ~fs[0];
  wire sw_clk = step & (fs[1:0] == 2'd2);
  wire env_clk = step & (fs == 3'd7);
  wire [6:0] a10; wire [7:0] a11, a12, a13, a14; wire on1; wire [3:0] l1; wire dac1;
  wire [6:0] b10; wire [7:0] b11, b12, b13, b14; wire on2; wire [3:0] l2; wire dac2;
  wire [7:0] c0, c1, c2, c3, c4, cram; wire on3; wire [3:0] l3; wire dac3;
  wire [7:0] n2, n3, n4; wire on4; wire [3:0] l4; wire dac4;
  gb_pulse ch1 (.clk(clk), .ce(ce), .power(pw_n & ~res), .has_sweep(1'b1), .len_clk(len_clk), .env_clk(env_clk),
                .sw_clk(sw_clk), .next_odd(next_odd), .d(d),
                .w0(we & (a == 8'h10)), .w1(we & (a == 8'h11)), .w2(we & (a == 8'h12)),
                .w3(we & (a == 8'h13)), .w4(we & (a == 8'h14)),
                .nr0(a10), .nr1(a11), .nr2(a12), .nr3(a13), .nr4(a14), .on(on1), .lvl(l1), .dac_on(dac1));
  gb_pulse ch2 (.clk(clk), .ce(ce), .power(pw_n & ~res), .has_sweep(1'b0), .len_clk(len_clk), .env_clk(env_clk),
                .sw_clk(1'b0), .next_odd(next_odd), .d(d),
                .w0(1'b0), .w1(we & (a == 8'h16)), .w2(we & (a == 8'h17)),
                .w3(we & (a == 8'h18)), .w4(we & (a == 8'h19)),
                .nr0(b10), .nr1(b11), .nr2(b12), .nr3(b13), .nr4(b14), .on(on2), .lvl(l2), .dac_on(dac2));
  gb_wave ch3 (.clk(clk), .ce(ce), .half(half), .power(pw_n & ~res), .len_clk(len_clk), .next_odd(next_odd), .d(d),
               .w0(we & (a == 8'h1A)), .w1(we & (a == 8'h1B)), .w2(we & (a == 8'h1C)),
               .w3(we & (a == 8'h1D)), .w4(we & (a == 8'h1E)),
               .ram_we(we & (a[7:4] == 4'h3)), .ram_a(a[3:0]),
               .nr0(c0), .nr1(c1), .nr2(c2), .nr3(c3), .nr4(c4), .on(on3), .lvl(l3), .dac_on(dac3),
               .ram_q(cram));
  gb_noise ch4 (.clk(clk), .ce(ce), .power(pw_n & ~res), .len_clk(len_clk), .env_clk(env_clk), .next_odd(next_odd),
                .d(d), .w1(we & (a == 8'h20)), .w2(we & (a == 8'h21)), .w3(we & (a == 8'h22)),
                .w4(we & (a == 8'h23)),
                .nr2(n2), .nr3(n3), .nr4(n4), .on(on4), .lvl(l4), .dac_on(dac4));
  always @(posedge clk) begin
    if (ce & res) begin
      power <= 1'b1; fs <= 3'd0; nr50 <= 8'h77; nr51 <= 8'hF3;
    end else if (ce) begin
      if (step) fs <= fs + 3'd1;
      if (w52) begin
        power <= d[7];
        if (d[7] & ~power) fs <= 3'd0;
        if (~d[7]) begin nr50 <= 8'd0; nr51 <= 8'd0; end
      end
      if (w50 & power) nr50 <= d;
      if (w51 & power) nr51 <= d;
    end
  end
  // Reads: the masks of the unwritable bits are ORed in.
  always @* case (a)
    8'h10: q = {1'b1, a10};
    8'h11: q = {a11[7:6], 6'h3F};
    8'h12: q = a12;
    8'h13: q = 8'hFF;
    8'h14: q = {1'b1, a14[6], 6'h3F};
    8'h16: q = {b11[7:6], 6'h3F};
    8'h17: q = b12;
    8'h18: q = 8'hFF;
    8'h19: q = {1'b1, b14[6], 6'h3F};
    8'h1A: q = {c0[7], 7'h7F};
    8'h1C: q = {1'b1, c2[6:5], 5'h1F};
    8'h1E: q = {1'b1, c4[6], 6'h3F};
    8'h21: q = n2;
    8'h22: q = n3;
    8'h23: q = {1'b1, n4[6], 6'h3F};
    8'h24: q = nr50;
    8'h25: q = nr51;
    8'h26: q = {power, 3'b111, on4, on3, on2, on1};
    default: q = (a[7:4] == 4'h3) ? cram : 8'hFF;
  endcase
  // The mix: each DAC is 2 * level - 15 when on.
  function signed [5:0] ana(input dac, input [3:0] lvl);
    ana = dac ? ($signed({2'b00, lvl, 1'b0}) - 6'sd15) : 6'sd0;
  endfunction
  wire signed [5:0] s1 = ana(dac1, l1), s2 = ana(dac2, l2), s3 = ana(dac3, l3), s4 = ana(dac4, l4);
  wire signed [6:0] sum_l = (nr51[4] ? s1 : 6'sd0) + (nr51[5] ? s2 : 6'sd0)
                          + (nr51[6] ? s3 : 6'sd0) + (nr51[7] ? s4 : 6'sd0);
  wire signed [6:0] sum_r = (nr51[0] ? s1 : 6'sd0) + (nr51[1] ? s2 : 6'sd0)
                          + (nr51[2] ? s3 : 6'sd0) + (nr51[3] ? s4 : 6'sd0);
  wire signed [4:0] vol_l = {2'b00, nr50[6:4]} + 5'sd1, vol_r = {2'b00, nr50[2:0]} + 5'sd1;
  // The outputs are registers, updated with the channels' clocks (`ce` and
  // `half`) from what the channels show just before the edge: the mix is
  // worked out only when something can have changed, and the speakers read
  // a plain register.
  reg signed [9:0] left_r, right_r;
  always @(posedge clk) if (ce | half) begin
    left_r <= (power & ~res) ? sum_l * vol_l : 10'sd0;
    right_r <= (power & ~res) ? sum_r * vol_r : 10'sd0;
  end
  assign left = left_r;
  assign right = right_r;
endmodule
