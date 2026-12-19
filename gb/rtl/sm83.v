// The SM83, the Game Boy's CPU core, hand-written at M-cycle level
// (docs/gameboy-plan.md).
//
// One enabled tick (`ce`) is one M-cycle (four dots of the 4.194304 MHz
// clock), and every M-cycle is at most one bus access: `rd` or `wr` at
// `addr`. The bus trace is the real CPU's, M-cycle for M-cycle (what the
// SingleStepTests `sm83` vectors check): an instruction of n M-cycles is
// its opcode fetch followed by n - 1 more cycles.
//
// The real core overlaps fetch and execute: the last step of an
// instruction happens during the fetch of the next opcode. Here the fetch
// cycle (m = 0) decodes `din` directly instead, so a one-cycle instruction
// (`ADD A,B`) is complete in its own fetch cycle and no state is carried
// into the next instruction. The bus sees the same thing.
//
// `addr`, `dout`, `rd` and `wr` depend only on state, never on `din` or
// `irq` (Moore outputs): memories and devices read combinationally within
// the tick, and this is what keeps CPU -> decode -> device -> din -> CPU
// free of loops. The fetch-cycle decode of `din` only feeds registers.
//
// `irq` is IE & IF (bit 0 vertical blank .. bit 4 joypad), `iack` the
// one-hot interrupt taken, in the cycle its vector is chosen (the last of
// the five dispatch cycles: a cancelled dispatch jumps to $0000).
// STOP is treated as HALT. The eleven undefined opcodes do nothing.
module sm83 (input clk, input ce, input res, input [7:0] din, input [4:0] irq,
             output reg [15:0] addr, output reg [7:0] dout, output reg wr, output reg rd,
             output sync, output reg [4:0] iack);
  // State. Every register is a module instance (`a_reg`, `pc_reg`, ...),
  // so it has a stable path after the import that tests read and poke.
  wire [7:0] ir, a, f, b, c, d, e, h, l, w, z;
  wire [15:0] sp, pc;
  wire [2:0] m;                       // the M-cycle of the instruction
  wire cb;                            // the next fetch is a CB-prefixed opcode
  wire ime, ei;                       // interrupts enabled; EI's delayed enable
  wire halted, isr;                   // in HALT; in an interrupt dispatch
  wire hbug;                          // the next fetch does not advance PC

  reg [7:0] ir_n, a_n, f_n, b_n, c_n, d_n, e_n, h_n, l_n, w_n, z_n;
  reg [15:0] sp_n, pc_n;
  reg [2:0] m_n;
  reg cb_n, ime_n, ei_n, halted_n, isr_n, hbug_n;

  wire fetch = m == 3'd0;
  wire [15:0] bc = {b, c}, de = {d, e}, hl = {h, l}, wz = {w, z};

  // Register selects: by the fetched opcode (din) and by the latched one.
  function [7:0] pick(input [2:0] i, input [7:0] rb, input [7:0] rc, input [7:0] rd_,
                      input [7:0] re, input [7:0] rh, input [7:0] rl, input [7:0] ra);
    case (i)
      3'd0: pick = rb;
      3'd1: pick = rc;
      3'd2: pick = rd_;
      3'd3: pick = re;
      3'd4: pick = rh;
      3'd5: pick = rl;
      default: pick = ra;
    endcase
  endfunction
  wire [7:0] src_lo = pick(din[2:0], b, c, d, e, h, l, a);
  wire [7:0] src_hi = pick(din[5:3], b, c, d, e, h, l, a);
  wire [7:0] src_ir = pick(ir[2:0], b, c, d, e, h, l, a);
  reg [15:0] rr;                              // BC, DE, HL, SP by ir[5:4]
  always @* case (ir[5:4])
    2'd0: rr = bc;
    2'd1: rr = de;
    2'd2: rr = hl;
    default: rr = sp;
  endcase
  reg [15:0] pp;                              // BC, DE, HL, AF by ir[5:4]
  always @* case (ir[5:4])
    2'd0: pp = bc;
    2'd1: pp = de;
    2'd2: pp = hl;
    default: pp = {a, f};
  endcase
  reg cond;                                   // NZ, Z, NC, C by ir[4:3]
  always @* case (ir[4:3])
    2'd0: cond = ~f[7];
    2'd1: cond = f[7];
    2'd2: cond = ~f[4];
    default: cond = f[4];
  endcase

  // The 8-bit ALU: A op (a register in the fetch cycle, else the bus).
  wire [2:0] alu_op = fetch ? din[5:3] : ir[5:3];
  wire [7:0] alu_b = fetch ? src_lo : din;
  wire sub = (alu_op == 3'd2) | (alu_op == 3'd3) | (alu_op == 3'd7);
  wire ci = ((alu_op == 3'd1) | (alu_op == 3'd3)) & f[4];
  wire [7:0] bb = sub ? ~alu_b : alu_b;
  wire [8:0] sum = {1'b0, a} + {1'b0, bb} + {8'd0, sub ^ ci};
  wire hc = a[4] ^ bb[4] ^ sum[4];
  wire sz = sum[7:0] == 8'd0;
  reg [7:0] alu_r;
  reg [3:0] alu_f;
  always @* case (alu_op)
    3'd4: begin alu_r = a & alu_b; alu_f = {alu_r == 8'd0, 3'b010}; end
    3'd5: begin alu_r = a ^ alu_b; alu_f = {alu_r == 8'd0, 3'b000}; end
    3'd6: begin alu_r = a | alu_b; alu_f = {alu_r == 8'd0, 3'b000}; end
    3'd7: begin alu_r = a; alu_f = {sz, 1'b1, ~hc, ~sum[8]}; end
    default: begin alu_r = sum[7:0]; alu_f = {sz, sub, sub ^ hc, sub ^ sum[8]}; end
  endcase

  // INC and DEC of a register (fetch cycle) and of the byte read from (HL).
  wire [7:0] id_r = src_hi + (din[0] ? 8'hFF : 8'h01);
  wire [3:0] id_f = {id_r == 8'd0, din[0], din[0] ? src_hi[3:0] == 4'h0 : src_hi[3:0] == 4'hF, f[4]};
  wire [7:0] mid_r = z + (ir[0] ? 8'hFF : 8'h01);
  wire [3:0] mid_f = {mid_r == 8'd0, ir[0], ir[0] ? z[3:0] == 4'h0 : z[3:0] == 4'hF, f[4]};

  // Rotates and shifts: {carry out, result}.
  function [8:0] shf(input [2:0] o, input [7:0] v, input cin);
    case (o)
      3'd0: shf = {v[7], v[6:0], v[7]};
      3'd1: shf = {v[0], v[0], v[7:1]};
      3'd2: shf = {v[7], v[6:0], cin};
      3'd3: shf = {v[0], cin, v[7:1]};
      3'd4: shf = {v[7], v[6:0], 1'b0};
      3'd5: shf = {v[0], v[7], v[7:1]};
      3'd6: shf = {1'b0, v[3:0], v[7:4]};
      default: shf = {v[0], 1'b0, v[7:1]};
    endcase
  endfunction
  // A CB-prefixed operation `o` on `v`: {flags, result}. BIT only sets flags.
  function [11:0] cbop(input [7:0] o, input [7:0] v, input [3:0] fl);
    reg [8:0] s;
    reg [7:0] bit_;
    begin
      s = shf(o[5:3], v, fl[0]);
      bit_ = 8'd1 << o[5:3];
      case (o[7:6])
        2'd0: cbop = {s[7:0] == 8'd0, 2'b00, s[8], s[7:0]};
        2'd1: cbop = {(v & bit_) == 8'd0, 2'b01, fl[0], v};
        2'd2: cbop = {fl, v & ~bit_};
        default: cbop = {fl, v | bit_};
      endcase
    end
  endfunction
  wire [11:0] cb_r = cbop(din, src_lo, f[7:4]);   // on a register, in the fetch cycle
  wire [11:0] cb_m = cbop(ir, z, f[7:4]);         // on the byte read from (HL)
  wire [8:0] acc_s = shf({1'b0, din[4:3]}, a, f[4]);

  // DAA.
  wire daa_lo = f[5] | (~f[6] & (a[3:0] > 4'd9));
  wire daa_hi = f[4] | (~f[6] & (a > 8'h99));
  wire [7:0] daa_adj = {1'b0, daa_hi, daa_hi, 2'b00, daa_lo, daa_lo, 1'b0};
  wire [7:0] daa_r = f[6] ? a - daa_adj : a + daa_adj;

  // 16-bit helpers.
  wire [16:0] hl_sum = {1'b0, hl} + {1'b0, rr};
  wire hl_h = h[4] ^ rr[12] ^ hl_sum[12];
  wire [15:0] ze = {{8{z[7]}}, z};
  wire [15:0] spe = sp + ze;
  wire spe_h = sp[4] ^ z[4] ^ spe[4];
  wire spe_c = sp[8] ^ z[7] ^ spe[8];
  wire [15:0] pc1 = pc + 16'd1;
  wire [15:0] vector = irq[0] ? 16'h0040 : irq[1] ? 16'h0048 : irq[2] ? 16'h0050
                     : irq[3] ? 16'h0058 : irq[4] ? 16'h0060 : 16'h0000;
  wire [4:0] grant = irq[0] ? 5'd1 : irq[1] ? 5'd2 : irq[2] ? 5'd4 : irq[3] ? 5'd8
                   : irq[4] ? 5'd16 : 5'd0;
  wire any_irq = |irq;

  reg done, we8;
  reg [2:0] wi8;
  reg [7:0] wv8;
  reg imm_z, imm_w, pop_z, pop_w, push_hi, push_lo, wr_reg;

  always @* begin
    ir_n = ir; a_n = a; f_n = f; b_n = b; c_n = c; d_n = d; e_n = e; h_n = h; l_n = l;
    w_n = w; z_n = z; sp_n = sp; pc_n = pc; m_n = m + 3'd1;
    cb_n = cb; ime_n = ime; ei_n = ei; halted_n = halted; isr_n = isr; hbug_n = hbug;
    addr = pc; dout = 8'd0; wr = 1'b0; rd = 1'b0; iack = 5'd0;
    done = 1'b0; we8 = 1'b0; wi8 = 3'd0; wv8 = 8'd0;
    imm_z = 1'b0; imm_w = 1'b0; pop_z = 1'b0; pop_w = 1'b0; push_hi = 1'b0; push_lo = 1'b0;

    if (fetch) begin
      // ── The fetch cycle: decode din. ─────────────────────────────────
      rd = ~halted;
      if (halted & ~any_irq) done = 1'b1;       // asleep: nothing happens
      else if (ime & any_irq & ~cb) begin
        halted_n = 1'b0;
        isr_n = 1'b1;                           // the opcode read is dropped
        ime_n = 1'b0;
        ei_n = 1'b0;                            // (EI; EI: no enable left for the handler)
      end else begin
        halted_n = 1'b0;                        // (a pending interrupt ends HALT)
        ir_n = din;
        if (hbug) hbug_n = 1'b0; else pc_n = pc1;
        if (ei) begin ime_n = 1'b1; ei_n = 1'b0; end
        if (cb) begin
          if (din[2:0] != 3'd6) begin
            done = 1'b1;
            f_n = {cb_r[11:8], 4'd0};
            we8 = din[7:6] != 2'd1; wi8 = din[2:0]; wv8 = cb_r[7:0];
          end
        end else casez (din)
          8'h00: done = 1'b1;
          8'h10: begin done = 1'b1; halted_n = ~any_irq; end
          8'h76: begin
            done = 1'b1;
            if (~any_irq) halted_n = 1'b1;
            else if (~ime & ~ei) hbug_n = 1'b1;
          end
          8'b00_???_10?: if (din[5:3] != 3'd6) begin   // INC r, DEC r
            done = 1'b1;
            we8 = 1'b1; wi8 = din[5:3]; wv8 = id_r; f_n = {id_f, 4'd0};
          end
          8'b00_0??_111: begin                     // RLCA RRCA RLA RRA
            done = 1'b1; a_n = acc_s[7:0]; f_n = {3'b000, acc_s[8], 4'd0};
          end
          8'h27: begin done = 1'b1; a_n = daa_r; f_n = {daa_r == 8'd0, f[6], 1'b0, daa_hi, 4'd0}; end
          8'h2F: begin done = 1'b1; a_n = ~a; f_n = {f[7], 2'b11, f[4], 4'd0}; end
          8'h37: begin done = 1'b1; f_n = {f[7], 3'b001, 4'd0}; end
          8'h3F: begin done = 1'b1; f_n = {f[7], 2'b00, ~f[4], 4'd0}; end
          8'b01_???_???: if (din[5:3] != 3'd6 && din[2:0] != 3'd6) begin   // LD r,r'
            done = 1'b1; we8 = 1'b1; wi8 = din[5:3]; wv8 = src_lo;
          end
          8'b10_???_???: if (din[2:0] != 3'd6) begin   // ALU A,r
            done = 1'b1; a_n = alu_r; f_n = {alu_f, 4'd0};
          end
          8'hE9: begin done = 1'b1; pc_n = hl; end
          8'hF3: begin done = 1'b1; ime_n = 1'b0; ei_n = 1'b0; end
          8'hFB: begin done = 1'b1; ei_n = 1'b1; end
          8'hCB: begin done = 1'b1; cb_n = 1'b1; end
          8'hD3, 8'hDB, 8'hDD, 8'hE3, 8'hE4, 8'hEB, 8'hEC, 8'hED, 8'hF4, 8'hFC, 8'hFD:
            done = 1'b1;
          default: ;
        endcase
      end
    end else if (isr) begin
      // ── Interrupt dispatch: two internal cycles, push PC, jump. ──────
      case (m)
        3'd1: ;
        3'd2: sp_n = sp - 16'd1;
        3'd3: push_hi = 1'b1;
        default: begin
          push_lo = 1'b1; pc_n = vector; iack = grant; isr_n = 1'b0; done = 1'b1;
        end
      endcase
    end else if (cb) begin
      // ── CB-prefixed operations on (HL). ──────────────────────────────
      addr = hl;
      if (m == 3'd1) begin
        rd = 1'b1; z_n = din;
        if (ir[7:6] == 2'd1) begin
          done = 1'b1; f_n = {~din[ir[5:3]], 2'b01, f[4], 4'd0};
        end
      end else begin
        wr = 1'b1; dout = cb_m[7:0]; f_n = {cb_m[11:8], 4'd0}; done = 1'b1;
      end
    end else casez (ir)
      // ── Later cycles of the unprefixed instructions. ─────────────────
      8'h08: case (m)                                // LD (nn),SP
        3'd1: imm_z = 1'b1;
        3'd2: imm_w = 1'b1;
        3'd3: begin addr = wz; wr = 1'b1; dout = sp[7:0]; {w_n, z_n} = wz + 16'd1; end
        default: begin addr = wz; wr = 1'b1; dout = sp[15:8]; done = 1'b1; end
      endcase
      8'h18: if (m == 3'd1) imm_z = 1'b1;            // JR e
             else begin pc_n = pc + ze; done = 1'b1; end
      8'b001_??_000: if (m == 3'd1) begin imm_z = 1'b1; done = ~cond; end   // JR cc,e
                     else begin pc_n = pc + ze; done = 1'b1; end
      8'b00_??_0001: begin                           // LD rr,nn
        addr = pc; rd = 1'b1; pc_n = pc1;
        if (m == 3'd1) case (ir[5:4])
          2'd0: c_n = din;
          2'd1: e_n = din;
          2'd2: l_n = din;
          default: sp_n[7:0] = din;
        endcase else begin
          done = 1'b1;
          case (ir[5:4])
            2'd0: b_n = din;
            2'd1: d_n = din;
            2'd2: h_n = din;
            default: sp_n[15:8] = din;
          endcase
        end
      end
      8'b00_??_1001: begin                           // ADD HL,rr
        done = 1'b1; {h_n, l_n} = hl_sum[15:0]; f_n = {f[7], 1'b0, hl_h, hl_sum[16], 4'd0};
      end
      8'b000_?_0010: begin                           // LD (BC),A  LD (DE),A
        addr = ir[4] ? de : bc; wr = 1'b1; dout = a; done = 1'b1;
      end
      8'b001_?_0010: begin                           // LD (HL+),A  LD (HL-),A
        addr = hl; wr = 1'b1; dout = a; done = 1'b1;
        {h_n, l_n} = ir[4] ? hl - 16'd1 : hl + 16'd1;
      end
      8'b000_?_1010: begin                           // LD A,(BC)  LD A,(DE)
        addr = ir[4] ? de : bc; rd = 1'b1; a_n = din; done = 1'b1;
      end
      8'b001_?_1010: begin                           // LD A,(HL+)  LD A,(HL-)
        addr = hl; rd = 1'b1; a_n = din; done = 1'b1;
        {h_n, l_n} = ir[4] ? hl - 16'd1 : hl + 16'd1;
      end
      8'b00_???_011: begin                           // INC rr, DEC rr
        done = 1'b1;
        case (ir[5:4])
          2'd0: {b_n, c_n} = ir[3] ? bc - 16'd1 : bc + 16'd1;
          2'd1: {d_n, e_n} = ir[3] ? de - 16'd1 : de + 16'd1;
          2'd2: {h_n, l_n} = ir[3] ? hl - 16'd1 : hl + 16'd1;
          default: sp_n = ir[3] ? sp - 16'd1 : sp + 16'd1;
        endcase
      end
      8'b0011_010_?: begin                           // INC (HL), DEC (HL)
        addr = hl;
        if (m == 3'd1) begin rd = 1'b1; z_n = din; end
        else begin wr = 1'b1; dout = mid_r; f_n = {mid_f, 4'd0}; done = 1'b1; end
      end
      8'h36: if (m == 3'd1) imm_z = 1'b1;            // LD (HL),n
             else begin addr = hl; wr = 1'b1; dout = z; done = 1'b1; end
      8'b00_???_110: begin                           // LD r,n
        addr = pc; rd = 1'b1; pc_n = pc1; done = 1'b1;
        we8 = 1'b1; wi8 = ir[5:3]; wv8 = din;
      end
      8'b01_110_???: begin                           // LD (HL),r
        addr = hl; wr = 1'b1; dout = src_ir; done = 1'b1;
      end
      8'b01_???_110: begin                           // LD r,(HL)
        addr = hl; rd = 1'b1; done = 1'b1; we8 = 1'b1; wi8 = ir[5:3]; wv8 = din;
      end
      8'b10_???_110: begin                           // ALU A,(HL)
        addr = hl; rd = 1'b1; done = 1'b1; a_n = alu_r; f_n = {alu_f, 4'd0};
      end
      8'b11_???_110: begin                           // ALU A,n
        addr = pc; rd = 1'b1; pc_n = pc1; done = 1'b1; a_n = alu_r; f_n = {alu_f, 4'd0};
      end
      8'b110_??_000: case (m)                        // RET cc
        3'd1: done = ~cond;
        3'd2: pop_z = 1'b1;
        3'd3: pop_w = 1'b1;
        default: begin pc_n = wz; done = 1'b1; end
      endcase
      8'hE0: if (m == 3'd1) imm_z = 1'b1;            // LDH (n),A
             else begin addr = {8'hFF, z}; wr = 1'b1; dout = a; done = 1'b1; end
      8'hF0: if (m == 3'd1) imm_z = 1'b1;            // LDH A,(n)
             else begin addr = {8'hFF, z}; rd = 1'b1; a_n = din; done = 1'b1; end
      8'hE8: case (m)                                // ADD SP,e
        3'd1: imm_z = 1'b1;
        3'd2: ;
        default: begin sp_n = spe; f_n = {2'b00, spe_h, spe_c, 4'd0}; done = 1'b1; end
      endcase
      8'hF8: if (m == 3'd1) imm_z = 1'b1;            // LD HL,SP+e
             else begin {h_n, l_n} = spe; f_n = {2'b00, spe_h, spe_c, 4'd0}; done = 1'b1; end
      8'b11_??_0001: begin                           // POP rr
        addr = sp; rd = 1'b1; sp_n = sp + 16'd1;
        if (m == 3'd1) case (ir[5:4])
          2'd0: c_n = din;
          2'd1: e_n = din;
          2'd2: l_n = din;
          default: f_n = {din[7:4], 4'd0};
        endcase else begin
          done = 1'b1;
          case (ir[5:4])
            2'd0: b_n = din;
            2'd1: d_n = din;
            2'd2: h_n = din;
            default: a_n = din;
          endcase
        end
      end
      8'hC9, 8'hD9: case (m)                         // RET, RETI
        3'd1: pop_z = 1'b1;
        3'd2: pop_w = 1'b1;
        default: begin pc_n = wz; done = 1'b1; if (ir[4]) ime_n = 1'b1; end
      endcase
      8'hF9: begin sp_n = hl; done = 1'b1; end       // LD SP,HL
      8'b110_??_010: case (m)                        // JP cc,nn
        3'd1: imm_z = 1'b1;
        3'd2: begin imm_w = 1'b1; done = ~cond; end
        default: begin pc_n = wz; done = 1'b1; end
      endcase
      8'hC3: case (m)                                // JP nn
        3'd1: imm_z = 1'b1;
        3'd2: imm_w = 1'b1;
        default: begin pc_n = wz; done = 1'b1; end
      endcase
      8'hE2: begin addr = {8'hFF, c}; wr = 1'b1; dout = a; done = 1'b1; end   // LD (C),A
      8'hF2: begin addr = {8'hFF, c}; rd = 1'b1; a_n = din; done = 1'b1; end  // LD A,(C)
      8'hEA: case (m)                                // LD (nn),A
        3'd1: imm_z = 1'b1;
        3'd2: imm_w = 1'b1;
        default: begin addr = wz; wr = 1'b1; dout = a; done = 1'b1; end
      endcase
      8'hFA: case (m)                                // LD A,(nn)
        3'd1: imm_z = 1'b1;
        3'd2: imm_w = 1'b1;
        default: begin addr = wz; rd = 1'b1; a_n = din; done = 1'b1; end
      endcase
      8'b110_??_100, 8'hCD: case (m)                 // CALL cc,nn  CALL nn
        3'd1: imm_z = 1'b1;
        3'd2: begin imm_w = 1'b1; done = ~ir[0] & ~cond; end
        3'd3: sp_n = sp - 16'd1;
        3'd4: push_hi = 1'b1;
        default: begin push_lo = 1'b1; pc_n = wz; done = 1'b1; end
      endcase
      8'b11_??_0101: case (m)                        // PUSH rr
        3'd1: sp_n = sp - 16'd1;
        3'd2: begin addr = sp; wr = 1'b1; dout = pp[15:8]; sp_n = sp - 16'd1; end
        default: begin addr = sp; wr = 1'b1; dout = pp[7:0]; done = 1'b1; end
      endcase
      8'b11_???_111: case (m)                        // RST
        3'd1: sp_n = sp - 16'd1;
        3'd2: push_hi = 1'b1;
        default: begin push_lo = 1'b1; pc_n = {10'd0, ir[5:3], 3'd0}; done = 1'b1; end
      endcase
      default: done = 1'b1;
    endcase

    // Shared steps.
    if (imm_z | imm_w) begin addr = pc; rd = 1'b1; pc_n = pc1; end
    if (pop_z | pop_w) begin addr = sp; rd = 1'b1; sp_n = sp + 16'd1; end
    if (imm_z | pop_z) z_n = din;
    if (imm_w | pop_w) w_n = din;
    if (push_hi) begin addr = sp; wr = 1'b1; dout = pc[15:8]; sp_n = sp - 16'd1; end
    if (push_lo) begin addr = sp; wr = 1'b1; dout = pc[7:0]; end
    if (we8) case (wi8)
      3'd0: b_n = wv8;
      3'd1: c_n = wv8;
      3'd2: d_n = wv8;
      3'd3: e_n = wv8;
      3'd4: h_n = wv8;
      3'd5: l_n = wv8;
      3'd6: ;
      default: a_n = wv8;
    endcase
    if (done) begin
      m_n = 3'd0;
      if (~fetch) cb_n = 1'b0;
      else if (cb & ~halted) cb_n = 1'b0;
    end
  end

  assign sync = fetch & ~cb & ~halted;

  // Reset (sampled with `ce`, so that nothing here is live between
  // M-cycles) clears the sequencing state; the data registers keep theirs.
  sm83_r16 pc_reg (clk, ce, res ? 16'd0 : pc_n, pc);
  sm83_r3 m_reg (clk, ce, res ? 3'd0 : m_n, m);
  sm83_r1 cb_reg (clk, ce, ~res & cb_n, cb);
  sm83_r1 ime_reg (clk, ce, ~res & ime_n, ime);
  sm83_r1 ei_reg (clk, ce, ~res & ei_n, ei);
  sm83_r1 halted_reg (clk, ce, ~res & halted_n, halted);
  sm83_r1 isr_reg (clk, ce, ~res & isr_n, isr);
  sm83_r1 hbug_reg (clk, ce, ~res & hbug_n, hbug);
  sm83_r8 ir_reg (clk, ce, ir_n, ir);
  sm83_r8 a_reg (clk, ce, a_n, a);
  sm83_r8 f_reg (clk, ce, f_n, f);
  sm83_r8 b_reg (clk, ce, b_n, b);
  sm83_r8 c_reg (clk, ce, c_n, c);
  sm83_r8 d_reg (clk, ce, d_n, d);
  sm83_r8 e_reg (clk, ce, e_n, e);
  sm83_r8 h_reg (clk, ce, h_n, h);
  sm83_r8 l_reg (clk, ce, l_n, l);
  sm83_r8 w_reg (clk, ce, w_n, w);
  sm83_r8 z_reg (clk, ce, z_n, z);
  sm83_r16 sp_reg (clk, ce, sp_n, sp);
endmodule

module sm83_r1 (input clk, input en, input d, output reg q);
  always @(posedge clk) if (en) q <= d;
endmodule
module sm83_r3 (input clk, input en, input [2:0] d, output reg [2:0] q);
  always @(posedge clk) if (en) q <= d;
endmodule
module sm83_r8 (input clk, input en, input [7:0] d, output reg [7:0] q);
  always @(posedge clk) if (en) q <= d;
endmodule
module sm83_r16 (input clk, input en, input [15:0] d, output reg [15:0] q);
  always @(posedge clk) if (en) q <= d;
endmodule
