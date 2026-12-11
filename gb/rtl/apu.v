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

// Each channel keeps its state in two or three words and works out their
// next values in a combinational block that walks the events in order
// (the model's order: the frame sequencer's, the timer's, the CPU's), then
// loads them all on one enable: the channel's clock when something can
// change (it plays, or an event or a write falls on it). Idle channels cost
// the simulator almost nothing: one region guarded by one condition.

// Pulse channel 1, with the sweep (`gb_pulse`), and 2, without it (`gb_pulse2`).
module gb_pulse (input clk, input ce, input [11:0] cyc, input power, input has_sweep,
                 input len_clk, input env_clk, input sw_clk, input next_odd,
                 input [7:0] d, input w0, input w1, input w2, input w3, input w4,
                 output [6:0] nr0, output [7:0] nr1, output [7:0] nr2,
                 output [7:0] nr3, output [7:0] nr4, output on,
                 output [3:0] lvl, output dac_on);
  reg [34:0] cfg;          // {nr0, nr1, nr2, nr3, {length enable, frequency high bits}}
  reg [47:0] run;          // {on, length, due, pos, vol, env_timer, shadow, sw_timer, sw_on, neg_used}
  wire [6:0] r0 = cfg[34:28];
  wire [7:0] r1 = cfg[27:20];
  wire [7:0] r2 = cfg[19:12];
  wire [7:0] r3 = cfg[11:4];
  wire [3:0] r4 = cfg[3:0];
  wire r_on = run[47];
  wire [6:0] r_len = run[46:40];
  wire [11:0] r_due = run[39:28];       // the M-cycle (mod 4096) the duty step is due in
  wire [2:0] r_pos = run[27:25];
  wire [3:0] r_vol = run[24:21];
  wire [3:0] r_env = run[20:17];
  wire [10:0] r_shadow = run[16:6];
  wire [3:0] r_swt = run[5:2];
  wire r_swon = run[1];
  wire r_neg = run[0];
  assign nr0 = r0; assign nr1 = r1; assign nr2 = r2; assign nr3 = r3;
  assign nr4 = {1'b0, r4[3], 3'd0, r4[2:0]};
  assign on = r_on;
  assign dac_on = r2[7:3] != 5'd0;
  reg [7:0] pat;
  always @* case (r1[7:6])
    2'd0: pat = 8'b00000001;
    2'd1: pat = 8'b10000001;
    2'd2: pat = 8'b10000111;
    default: pat = 8'b01111110;
  endcase
  assign lvl = (r_on & pat[3'd7 - r_pos]) ? r_vol : 4'd0;
  // The next state.
  reg [6:0] n0, n_len;
  reg [7:0] n1, n2, n3;
  reg [3:0] n4, n_vol, n_env, n_swt;
  reg [11:0] n_due, sw_new, sw_delta;
  reg [10:0] n_shadow;
  reg [2:0] n_pos;
  reg n_on, n_swon, n_neg, was_len, was_on, was_neg;
  task sweep_calc;
    begin
      sw_delta = {1'b0, n_shadow} >> n0[2:0];
      if (n0[3]) begin n_neg = 1'b1; sw_new = {1'b0, n_shadow} - sw_delta; end
      else sw_new = {1'b0, n_shadow} + sw_delta;
      if (sw_new > 12'd2047) n_on = 1'b0;
    end
  endtask
  wire wev = ~power | w0 | w1 | w2 | w3 | w4;
  always @* begin
    n0 = r0; n1 = r1; n2 = r2; n3 = r3; n4 = r4;
    n_on = r_on; n_len = r_len; n_due = r_due; n_pos = r_pos; n_vol = r_vol; n_env = r_env;
    n_shadow = r_shadow; n_swt = r_swt; n_swon = r_swon; n_neg = r_neg;
    sw_new = 12'd0; sw_delta = 12'd0; was_len = 1'b0; was_on = 1'b0; was_neg = 1'b0;
    if (power) begin
      // The frame sequencer's events.
      if (len_clk & n4[3] & (n_len != 7'd0)) begin
        n_len = n_len - 7'd1;
        if (n_len == 7'd0) n_on = 1'b0;
      end
      if (sw_clk & has_sweep & n_swon) begin
        n_swt = n_swt - 4'd1;
        if (n_swt == 4'd0) begin
          n_swt = (n0[6:4] != 3'd0) ? {1'b0, n0[6:4]} : 4'd8;
          if (n0[6:4] != 3'd0) begin
            sweep_calc;
            if (sw_new <= 12'd2047 && n0[2:0] != 3'd0) begin
              n_shadow = sw_new[10:0]; n3 = sw_new[7:0]; n4[2:0] = sw_new[10:8];
              sweep_calc;
            end
          end
        end
      end
      if (env_clk & n_on & (n2[2:0] != 3'd0)) begin
        n_env = n_env - 4'd1;
        if (n_env == 4'd0) begin
          n_env = {1'b0, n2[2:0]};
          if (n2[3] & (n_vol != 4'd15)) n_vol = n_vol + 4'd1;
          else if (~n2[3] & (n_vol != 4'd0)) n_vol = n_vol - 4'd1;
        end
      end
      // The timer: its period is counted from a free-running M-cycle count
      // (`cyc`), so that nothing changes between two steps.
      if (n_on & (cyc == r_due)) begin
        n_due = cyc + 12'd2048 - {1'b0, n4[2:0], n3};
        n_pos = n_pos + 3'd1;
      end
    end
    // The CPU's write (and what the APU being off does).
    if (wev) begin
      if (~power) begin
        n0 = 7'd0; n1 = 8'd0; n2 = 8'd0; n3 = 8'd0; n4 = 4'd0; n_on = 1'b0;
        n_due = 12'd0; n_pos = 3'd0; n_vol = 4'd0; n_env = 4'd0; n_shadow = 11'd0;
        n_swt = 4'd0; n_swon = 1'b0; n_neg = 1'b0;
        if (w1) n_len = 7'd64 - {1'b0, d[5:0]};                  // the DMG takes lengths while off
      end else begin
        if (w0) begin
          was_neg = n0[3]; n0 = d[6:0];
          if (n_neg & was_neg & ~d[3]) n_on = 1'b0;
        end
        if (w1) begin n1 = d; n_len = 7'd64 - {1'b0, d[5:0]}; end
        if (w2) begin n2 = d; if (d[7:3] == 5'd0) n_on = 1'b0; end
        if (w3) n3 = d;
        if (w4) begin
          was_len = n4[3];
          n4 = {d[6], d[2:0]};
          if (~was_len & d[6] & next_odd & (n_len != 7'd0)) begin
            n_len = n_len - 7'd1;
            if (n_len == 7'd0 & ~d[7]) n_on = 1'b0;
          end
          if (d[7]) begin
            if (n_len == 7'd0) begin
              n_len = 7'd64;
              if (d[6] & next_odd) n_len = 7'd63;
            end
            was_on = n_on;
            n_on = n2[7:3] != 5'd0;
            n_due = cyc + 12'd2048 - {1'b0, n4[2:0], n3};
            if (~was_on) n_pos = 3'd0;
            n_vol = n2[7:4];
            n_env = (n2[2:0] != 3'd0) ? {1'b0, n2[2:0]} : 4'd8;
            if (has_sweep) begin
              n_shadow = {n4[2:0], n3};
              n_swt = (n0[6:4] != 3'd0) ? {1'b0, n0[6:4]} : 4'd8;
              n_swon = (n0[6:4] != 3'd0) | (n0[2:0] != 3'd0);
              n_neg = 1'b0;
              if (n0[2:0] != 3'd0) sweep_calc;
            end
          end
        end
      end
    end
  end
  // One enable for all of it: the channel plays, or something happens to it.
  wire act = ce & ((r_on & (cyc == r_due)) | len_clk | env_clk | sw_clk | wev);
  always @(posedge clk) if (act) begin
    cfg <= {n0, n1, n2, n3, n4};
    run <= {n_on, n_len, n_due, n_pos, n_vol, n_env, n_shadow, n_swt, n_swon, n_neg};
  end
endmodule

module gb_pulse2 (input clk, input ce, input [11:0] cyc, input power,
                  input len_clk, input env_clk, input next_odd,
                  input [7:0] d, input w1, input w2, input w3, input w4,
                  output [7:0] nr1, output [7:0] nr2,
                 output [7:0] nr3, output [7:0] nr4, output on,
                 output [3:0] lvl, output dac_on);
  reg [27:0] cfg;          // {nr1, nr2, nr3, {length enable, frequency high bits}}
  reg [30:0] run;          // {on, length, due, pos, vol, env_timer}
  wire [7:0] r1 = cfg[27:20];
  wire [7:0] r2 = cfg[19:12];
  wire [7:0] r3 = cfg[11:4];
  wire [3:0] r4 = cfg[3:0];
  wire r_on = run[30];
  wire [6:0] r_len = run[29:23];
  wire [11:0] r_due = run[22:11];       // the M-cycle (mod 4096) the duty step is due in
  wire [2:0] r_pos = run[10:8];
  wire [3:0] r_vol = run[7:4];
  wire [3:0] r_env = run[3:0];
  assign nr1 = r1; assign nr2 = r2; assign nr3 = r3;
  assign nr4 = {1'b0, r4[3], 3'd0, r4[2:0]};
  assign on = r_on;
  assign dac_on = r2[7:3] != 5'd0;
  reg [7:0] pat;
  always @* case (r1[7:6])
    2'd0: pat = 8'b00000001;
    2'd1: pat = 8'b10000001;
    2'd2: pat = 8'b10000111;
    default: pat = 8'b01111110;
  endcase
  assign lvl = (r_on & pat[3'd7 - r_pos]) ? r_vol : 4'd0;
  // The next state.
  reg [6:0] n_len;
  reg [7:0] n1, n2, n3;
  reg [3:0] n4, n_vol, n_env;
  reg [11:0] n_due;
  reg [2:0] n_pos;
  reg n_on, was_len, was_on;
  wire wev = ~power | w1 | w2 | w3 | w4;
  always @* begin
    n1 = r1; n2 = r2; n3 = r3; n4 = r4;
    n_on = r_on; n_len = r_len; n_due = r_due; n_pos = r_pos; n_vol = r_vol; n_env = r_env;
    was_len = 1'b0; was_on = 1'b0;
    if (power) begin
      // The frame sequencer's events.
      if (len_clk & n4[3] & (n_len != 7'd0)) begin
        n_len = n_len - 7'd1;
        if (n_len == 7'd0) n_on = 1'b0;
      end
      if (env_clk & n_on & (n2[2:0] != 3'd0)) begin
        n_env = n_env - 4'd1;
        if (n_env == 4'd0) begin
          n_env = {1'b0, n2[2:0]};
          if (n2[3] & (n_vol != 4'd15)) n_vol = n_vol + 4'd1;
          else if (~n2[3] & (n_vol != 4'd0)) n_vol = n_vol - 4'd1;
        end
      end
      // The timer: its period is counted from a free-running M-cycle count
      // (`cyc`), so that nothing changes between two steps.
      if (n_on & (cyc == r_due)) begin
        n_due = cyc + 12'd2048 - {1'b0, n4[2:0], n3};
        n_pos = n_pos + 3'd1;
      end
    end
    // The CPU's write (and what the APU being off does).
    if (wev) begin
      if (~power) begin
        n1 = 8'd0; n2 = 8'd0; n3 = 8'd0; n4 = 4'd0; n_on = 1'b0;
        n_due = 12'd0; n_pos = 3'd0; n_vol = 4'd0; n_env = 4'd0;
        if (w1) n_len = 7'd64 - {1'b0, d[5:0]};                  // the DMG takes lengths while off
      end else begin
        if (w1) begin n1 = d; n_len = 7'd64 - {1'b0, d[5:0]}; end
        if (w2) begin n2 = d; if (d[7:3] == 5'd0) n_on = 1'b0; end
        if (w3) n3 = d;
        if (w4) begin
          was_len = n4[3];
          n4 = {d[6], d[2:0]};
          if (~was_len & d[6] & next_odd & (n_len != 7'd0)) begin
            n_len = n_len - 7'd1;
            if (n_len == 7'd0 & ~d[7]) n_on = 1'b0;
          end
          if (d[7]) begin
            if (n_len == 7'd0) begin
              n_len = 7'd64;
              if (d[6] & next_odd) n_len = 7'd63;
            end
            was_on = n_on;
            n_on = n2[7:3] != 5'd0;
            n_due = cyc + 12'd2048 - {1'b0, n4[2:0], n3};
            if (~was_on) n_pos = 3'd0;
            n_vol = n2[7:4];
            n_env = (n2[2:0] != 3'd0) ? {1'b0, n2[2:0]} : 4'd8;
          end
        end
      end
    end
  end
  // One enable for all of it: the channel plays, or something happens to it.
  wire act = ce & ((r_on & (cyc == r_due)) | len_clk | env_clk | wev);
  always @(posedge clk) if (act) begin
    cfg <= {n1, n2, n3, n4};
    run <= {n_on, n_len, n_due, n_pos, n_vol, n_env};
  end
endmodule

// The wave channel: 32 four-bit samples in 16 bytes of wave RAM, stepped
// every two dots (`half`: the middle of the M-cycle, and `ce`).
module gb_wave (input clk, input ce, input half, input [11:0] hcyc, input power,
                input len_clk, input next_odd,
                input [7:0] d, input w0, input w1, input w2, input w3, input w4,
                input ram_we, input [3:0] ram_a,
                output [7:0] nr0, output [7:0] nr1, output [7:0] nr2,
                output [7:0] nr3, output [7:0] nr4, output on,
                output [3:0] lvl, output dac_on, output [7:0] ram_q);
  reg [14:0] cfg;          // {dac, volume code, nr3, {length enable, frequency high bits}}
  reg [31:0] run;          // {on, length, due, pos, sample, just_read}
  wire r_dac = cfg[14];
  wire [1:0] r_code = cfg[13:12];
  wire [7:0] r3 = cfg[11:4];
  wire [3:0] r4 = cfg[3:0];
  wire r_on = run[31];
  wire [8:0] r_len = run[30:22];
  wire [11:0] r_due = run[21:10];       // the half cycle (mod 4096) the next sample is due in
  wire [4:0] r_pos = run[9:5];
  wire [3:0] r_buf = run[4:1];
  wire r_just = run[0];
  assign nr0 = {r_dac, 7'd0};
  assign nr1 = 8'd0;
  assign nr2 = {1'b0, r_code, 5'd0};
  assign nr3 = r3;
  assign nr4 = {1'b0, r4[3], 3'd0, r4[2:0]};
  assign on = r_on;
  assign dac_on = r_dac;
  assign lvl = (r_on & (r_code != 2'd0)) ? (r_buf >> (r_code - 2'd1)) : 4'd0;
  // The 16 bytes of wave RAM.
  reg [7:0] b0, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, b14, b15;
  // One read port: while the channel plays, the byte its next step reads,
  // and the CPU sees it only on the step that reads it ($FF otherwise);
  // when it is off, the byte the CPU asks for.
  wire will_read = r_on & (hcyc == r_due);
  wire [4:0] next_pos = r_pos + 5'd1;
  wire [3:0] ra = r_on ? next_pos[4:1] : ram_a;
  reg [7:0] rbyte;
  always @* case (ra)
    4'd0: rbyte = b0;   4'd1: rbyte = b1;   4'd2: rbyte = b2;   4'd3: rbyte = b3;
    4'd4: rbyte = b4;   4'd5: rbyte = b5;   4'd6: rbyte = b6;   4'd7: rbyte = b7;
    4'd8: rbyte = b8;   4'd9: rbyte = b9;   4'd10: rbyte = b10; 4'd11: rbyte = b11;
    4'd12: rbyte = b12; 4'd13: rbyte = b13; 4'd14: rbyte = b14; default: rbyte = b15;
  endcase
  assign ram_q = (~r_on | will_read) ? rbyte : 8'hFF;
  // The next state: the step (on `ce` and `half`, while it plays), then
  // on `ce` the frame sequencer's length clock, the CPU's register writes
  // and its wave RAM writes.
  reg n_dac, n_on, n_just, was_len;
  reg [1:0] n_code;
  reg [7:0] n3;
  reg [3:0] n4, n_buf;
  reg [8:0] n_len;
  reg [11:0] n_due;
  reg [4:0] n_pos, ci;
  reg [7:0] m0, m1, m2, m3, m4, m5, m6, m7, m8, m9, m10, m11, m12, m13, m14, m15;
  wire wev = ~power | w0 | w1 | w2 | w3 | w4;
  always @* begin
    n_dac = r_dac; n_code = r_code; n3 = r3; n4 = r4;
    n_on = r_on; n_len = r_len; n_due = r_due; n_pos = r_pos; n_buf = r_buf; n_just = r_just;
    was_len = 1'b0; ci = 5'd0;
    m0 = b0; m1 = b1; m2 = b2; m3 = b3; m4 = b4; m5 = b5; m6 = b6; m7 = b7;
    m8 = b8; m9 = b9; m10 = b10; m11 = b11; m12 = b12; m13 = b13; m14 = b14; m15 = b15;
    if (power) begin
      n_just = 1'b0;
      if (n_on & (hcyc == r_due)) begin
        begin
          n_due = hcyc + 12'd2048 - {1'b0, n4[2:0], n3};
          n_pos = next_pos;
          n_buf = n_pos[0] ? rbyte[3:0] : rbyte[7:4];
          n_just = 1'b1;
        end
      end
    end
    if (ce) begin
      if (power & len_clk & n4[3] & (n_len != 9'd0)) begin
        n_len = n_len - 9'd1;
        if (n_len == 9'd0) n_on = 1'b0;
      end
      if (wev) begin
        if (~power) begin
          n_dac = 1'b0; n_code = 2'd0; n3 = 8'd0; n4 = 4'd0; n_on = 1'b0;
          n_due = 12'd0; n_pos = 5'd0; n_buf = 4'd0; n_just = 1'b0;
          if (w1) n_len = 9'd256 - {1'b0, d};
        end else begin
          if (w0) begin n_dac = d[7]; if (~d[7]) n_on = 1'b0; end
          if (w1) n_len = 9'd256 - {1'b0, d};
          if (w2) n_code = d[6:5];
          if (w3) n3 = d;
          if (w4) begin
            was_len = n4[3];
            n4 = {d[6], d[2:0]};
            if (~was_len & d[6] & next_odd & (n_len != 9'd0)) begin
              n_len = n_len - 9'd1;
              if (n_len == 9'd0 & ~d[7]) n_on = 1'b0;
            end
            if (d[7]) begin
              if (n_on & (n_due == hcyc + 12'd1)) begin
                // The DMG's retrigger bug, when the next half cycle would
                // read a sample: the byte it reads, or the four bytes
                // around it, overwrite the first ones.
                ci = n_pos + 5'd1;                         // the byte index is ci[4:1]
                if (ci[4:3] == 2'd0) case (ci[2:1])
                  2'd1: m0 = m1;
                  2'd2: m0 = m2;
                  2'd3: m0 = m3;
                  default: m0 = m0;
                endcase else case (ci[4:3])
                  2'd1: begin m0 = m4;  m1 = m5;  m2 = m6;  m3 = m7;  end
                  2'd2: begin m0 = m8;  m1 = m9;  m2 = m10; m3 = m11; end
                  default: begin m0 = m12; m1 = m13; m2 = m14; m3 = m15; end
                endcase
              end
              if (n_len == 9'd0) begin
                n_len = 9'd256;
                if (d[6] & next_odd) n_len = 9'd255;
              end
              n_on = n_dac;
              n_due = hcyc + 12'd2048 - {1'b0, n4[2:0], n3} + 12'd3;
              n_pos = 5'd0;
            end
          end
        end
      end
      // Wave RAM, written by the CPU: the byte asked for while off, the byte
      // the channel has just read while it plays (nowhere on the other steps).
      if (ram_we & (~n_on | n_just)) case (n_on ? n_pos[4:1] : ram_a)
        4'd0: m0 = d;   4'd1: m1 = d;   4'd2: m2 = d;   4'd3: m3 = d;
        4'd4: m4 = d;   4'd5: m5 = d;   4'd6: m6 = d;   4'd7: m7 = d;
        4'd8: m8 = d;   4'd9: m9 = d;   4'd10: m10 = d; 4'd11: m11 = d;
        4'd12: m12 = d; 4'd13: m13 = d; 4'd14: m14 = d; default: m15 = d;
      endcase
    end
  end
  wire act = (ce | half) & ((r_on & (hcyc == r_due)) | (ce & (len_clk | wev)));
  always @(posedge clk) if (act) begin
    cfg <= {n_dac, n_code, n3, n4};
    run <= {n_on, n_len, n_due, n_pos, n_buf, n_just};
  end
  wire ram_act = ce & (ram_we | w4);
  always @(posedge clk) if (ram_act) begin
    b0 <= m0; b1 <= m1; b2 <= m2; b3 <= m3; b4 <= m4; b5 <= m5; b6 <= m6; b7 <= m7;
    b8 <= m8; b9 <= m9; b10 <= m10; b11 <= m11; b12 <= m12; b13 <= m13; b14 <= m14; b15 <= m15;
  end
endmodule

// The noise channel: a 15-bit LFSR, 7 bits wide in its short mode.
module gb_noise (input clk, input ce, input [19:0] cyc, input power,
                 input len_clk, input env_clk, input next_odd,
                 input [7:0] d, input w1, input w2, input w3, input w4,
                 output [7:0] nr2, output [7:0] nr3, output [7:0] nr4,
                 output on, output [3:0] lvl, output dac_on);
  reg [16:0] cfg;          // {nr2, nr3, length enable}
  reg [50:0] run;          // {on, length, due, lfsr, vol, env_timer}
  wire [7:0] r2 = cfg[16:9];
  wire [7:0] r3 = cfg[8:1];
  wire r4 = cfg[0];
  wire r_on = run[50];
  wire [6:0] r_len = run[49:43];
  wire [19:0] r_due = run[42:23];       // the M-cycle (mod 2^20) the LFSR is due in
  wire [14:0] r_lfsr = run[22:8];
  wire [3:0] r_vol = run[7:4];
  wire [3:0] r_env = run[3:0];
  assign nr2 = r2; assign nr3 = r3; assign nr4 = {1'b0, r4, 6'd0};
  assign on = r_on;
  assign dac_on = r2[7:3] != 5'd0;
  assign lvl = (r_on & ~r_lfsr[0]) ? r_vol : 4'd0;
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
  wire [19:0] period = {15'd0, divisor(r3[2:0])} << r3[7:4];
  reg [7:0] n2, n3;
  reg n4, n_on, was_len, x;
  reg [6:0] n_len;
  reg [19:0] n_due;
  reg [14:0] n_lfsr;
  reg [3:0] n_vol, n_env;
  wire wev = ~power | w1 | w2 | w3 | w4;
  always @* begin
    n2 = r2; n3 = r3; n4 = r4; n_on = r_on; n_len = r_len; n_due = r_due;
    n_lfsr = r_lfsr; n_vol = r_vol; n_env = r_env; was_len = 1'b0; x = 1'b0;
    if (power) begin
      if (len_clk & n4 & (n_len != 7'd0)) begin
        n_len = n_len - 7'd1;
        if (n_len == 7'd0) n_on = 1'b0;
      end
      if (env_clk & n_on & (n2[2:0] != 3'd0)) begin
        n_env = n_env - 4'd1;
        if (n_env == 4'd0) begin
          n_env = {1'b0, n2[2:0]};
          if (n2[3] & (n_vol != 4'd15)) n_vol = n_vol + 4'd1;
          else if (~n2[3] & (n_vol != 4'd0)) n_vol = n_vol - 4'd1;
        end
      end
      if (n_on & (cyc == r_due)) begin
        begin
          n_due = cyc + period;
          if (n3[7:4] < 4'd14) begin
            x = n_lfsr[0] ^ n_lfsr[1];
            n_lfsr = {x, n_lfsr[14:1]};
            if (n3[3]) n_lfsr[6] = x;
          end
        end
      end
    end
    if (wev) begin
      if (~power) begin
        n2 = 8'd0; n3 = 8'd0; n4 = 1'b0; n_on = 1'b0;
        n_due = 20'd0; n_lfsr = 15'h7FFF; n_vol = 4'd0; n_env = 4'd0;
        if (w1) n_len = 7'd64 - {1'b0, d[5:0]};
      end else begin
        if (w1) n_len = 7'd64 - {1'b0, d[5:0]};
        if (w2) begin n2 = d; if (d[7:3] == 5'd0) n_on = 1'b0; end
        if (w3) n3 = d;
        if (w4) begin
          was_len = n4;
          n4 = d[6];
          if (~was_len & d[6] & next_odd & (n_len != 7'd0)) begin
            n_len = n_len - 7'd1;
            if (n_len == 7'd0 & ~d[7]) n_on = 1'b0;
          end
          if (d[7]) begin
            if (n_len == 7'd0) begin
              n_len = 7'd64;
              if (d[6] & next_odd) n_len = 7'd63;
            end
            n_on = n2[7:3] != 5'd0;
            n_due = cyc + period;
            n_lfsr = 15'h7FFF;
            n_vol = n2[7:4];
            n_env = (n2[2:0] != 3'd0) ? {1'b0, n2[2:0]} : 4'd8;
          end
        end
      end
    end
  end
  wire act = ce & ((r_on & (cyc == r_due)) | len_clk | env_clk | wev);
  always @(posedge clk) if (act) begin
    cfg <= {n2, n3, n4};
    run <= {n_on, n_len, n_due, n_lfsr, n_vol, n_env};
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
  // Free-running counts of M-cycles and of half cycles: a channel's timer
  // is the count its next step is due at, so it changes nothing between steps.
  reg [19:0] cyc;
  reg [11:0] hcyc;
  always @(posedge clk) begin
    if (ce) cyc <= cyc + 20'd1;
    if (ce | half) hcyc <= hcyc + 12'd1;
  end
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
  wire [7:0] b11, b12, b13, b14; wire on2; wire [3:0] l2; wire dac2;
  wire [7:0] c0, c1, c2, c3, c4, cram; wire on3; wire [3:0] l3; wire dac3;
  wire [7:0] n2, n3, n4; wire on4; wire [3:0] l4; wire dac4;
  gb_pulse ch1 (.clk(clk), .ce(ce), .cyc(cyc[11:0]), .power(pw_n & ~res), .has_sweep(1'b1), .len_clk(len_clk), .env_clk(env_clk),
                .sw_clk(sw_clk), .next_odd(next_odd), .d(d),
                .w0(we & (a == 8'h10)), .w1(we & (a == 8'h11)), .w2(we & (a == 8'h12)),
                .w3(we & (a == 8'h13)), .w4(we & (a == 8'h14)),
                .nr0(a10), .nr1(a11), .nr2(a12), .nr3(a13), .nr4(a14), .on(on1), .lvl(l1), .dac_on(dac1));
  gb_pulse2 ch2 (.clk(clk), .ce(ce), .cyc(cyc[11:0]), .power(pw_n & ~res), .len_clk(len_clk), .env_clk(env_clk),
                 .next_odd(next_odd), .d(d),
                 .w1(we & (a == 8'h16)), .w2(we & (a == 8'h17)),
                 .w3(we & (a == 8'h18)), .w4(we & (a == 8'h19)),
                 .nr1(b11), .nr2(b12), .nr3(b13), .nr4(b14), .on(on2), .lvl(l2), .dac_on(dac2));
  gb_wave ch3 (.clk(clk), .ce(ce), .half(half), .hcyc(hcyc), .power(pw_n & ~res), .len_clk(len_clk), .next_odd(next_odd), .d(d),
               .w0(we & (a == 8'h1A)), .w1(we & (a == 8'h1B)), .w2(we & (a == 8'h1C)),
               .w3(we & (a == 8'h1D)), .w4(we & (a == 8'h1E)),
               .ram_we(we & (a[7:4] == 4'h3)), .ram_a(a[3:0]),
               .nr0(c0), .nr1(c1), .nr2(c2), .nr3(c3), .nr4(c4), .on(on3), .lvl(l3), .dac_on(dac3),
               .ram_q(cram));
  gb_noise ch4 (.clk(clk), .ce(ce), .cyc(cyc), .power(pw_n & ~res), .len_clk(len_clk), .env_clk(env_clk), .next_odd(next_odd),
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
  // The outputs are registers, loaded with the channels' clocks (`ce` and
  // `half`) from what the channels show just before the edge, and only when
  // something the mix depends on has changed since it was last worked out:
  // the speakers read a plain register, and a silent console pays for a
  // comparison.
  reg signed [9:0] left_r, right_r;
  reg [36:0] mkey;
  wire [36:0] ckey = {l1, l2, l3, l4, dac1, dac2, dac3, dac4, nr50, nr51, power & ~res};
  always @(posedge clk) if ((ce | half) & (ckey != mkey)) begin
    mkey <= ckey;
    left_r <= (power & ~res) ? sum_l * vol_l : 10'sd0;
    right_r <= (power & ~res) ? sum_r * vol_r : 10'sd0;
  end
  assign left = left_r;
  assign right = right_r;
endmodule
