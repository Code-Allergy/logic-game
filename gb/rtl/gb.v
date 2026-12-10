// The Game Boy (DMG) around the SM83: timer, the PPU, and `gameboy`, the
// console without its cartridge and screen (docs/gameboy-plan.md).
//
// One tick is one dot (4.194304 MHz). `ce` is high on the last dot of each
// M-cycle (one tick in four): the CPU, the timer and every CPU-side
// register change only then; the PPU's dot counter and pixel path run on
// every tick.

// DIV, TIMA, TMA, TAC. `cnt` is the system counter in M-cycles (its bits
// 13..6 are DIV). TIMA counts falling edges of `enable & counter bit`, so
// writes to DIV and TAC can clock it; an overflow reloads TMA and
// requests the interrupt one M-cycle later. Each M-cycle is "tick, then
// the CPU's access": reads return the values after this cycle's tick.
module gb_timer (input clk, input ce, input res, input [7:0] d,
                 input w_div, input w_tima, input w_tma, input w_tac,
                 output [7:0] div, output [7:0] tima_q, output [7:0] tma_q, output [2:0] tac_q,
                 output irq, output fs_edge);
  reg [13:0] cnt;
  reg [7:0] tima, tma;
  reg [2:0] tac;
  reg ovf;
  function sel(input [1:0] s, input [13:0] c);
    case (s)
      2'd0: sel = c[7];
      2'd1: sel = c[1];
      2'd2: sel = c[3];
      default: sel = c[5];
    endcase
  endfunction
  wire [13:0] cnt1 = cnt + 14'd1;
  wire bit0 = sel(tac[1:0], cnt), bit1 = sel(tac[1:0], cnt1);
  // The tick.
  wire inc_t = ~ovf & tac[2] & bit0 & ~bit1;
  wire [7:0] tima_t = ovf ? tma : inc_t ? tima + 8'd1 : tima;
  wire ovf_t = inc_t & (tima == 8'hFF);
  // The access, on the values after the tick.
  wire old_b = tac[2] & bit1;
  wire new_b = d[2] & sel(d[1:0], cnt1);
  wire inc_w = (w_div & old_b) | (w_tac & old_b & ~new_b);
  always @(posedge clk) begin
    if (ce & res) begin
      cnt <= 14'd0; tima <= 8'd0; tma <= 8'd0; tac <= 3'd0; ovf <= 1'b0;
    end else if (ce) begin
      cnt <= w_div ? 14'd0 : cnt1;
      if (w_tac) tac <= d[2:0];
      if (w_tma) tma <= d;
      if (inc_w) begin tima <= tima_t + 8'd1; ovf <= tima_t == 8'hFF; end
      else if (w_tima & ~ovf) begin tima <= d; ovf <= 1'b0; end
      else if (w_tma & ovf) begin tima <= d; ovf <= 1'b0; end
      else begin tima <= tima_t; ovf <= ovf_t; end
    end
  end
  assign div = cnt1[13:6];
  // DIV's bit 4 (the counter's bit 10) falling, by the counting or by a
  // write to DIV: the sound's frame sequencer's clock. As everywhere in
  // this module an M-cycle is "tick, then the CPU's access": the tick takes
  // bit 10 from `cnt` to `cnt1`, then a write to DIV clears it, so the write
  // pulls it down only if the tick left it up.
  assign fs_edge = (cnt[10] & ~cnt1[10]) | (w_div & cnt1[10]);
  assign tima_q = tima_t;
  assign tma_q = tma;
  assign tac_q = tac;
  assign irq = ovf;
endmodule

// Every dot and line predicate of the PPU, decoded once from two ROMs
// (one read per tick instead of a comparison per predicate):
//   d[0] mode 2 (dots 0-79)      d[1] mode 3 (80-251)
//   d[2] a pixel's dot (92-251)  d[3] 91: the beam goes to the next row
//   d[4] an OAM scan step (odd dots below 80: entry dot / 2)
//   d[5] dot 0   d[6] dot 252 (the line's end)   d[7] dot >= 4
//   d[8] dot 1   d[16:9] the pixel's column (dot - 92)
//   d[24:17] column + 8 (what sprite X positions are compared with)
//   d[25] a sprite row fetch (dots 80-89), d[29:26] for which slot
//   l[0] lines 0-143   l[1] line 144   l[2] line 153   l[3] line 0
module gb_ppu_decode (input [8:0] dot, input [7:0] line, output [29:0] d, output [3:0] l);
  function [29:0] dflags(input integer n);
    begin
      dflags = 30'd0;
      dflags[0] = n < 80;
      dflags[1] = n >= 80 && n < 252;
      dflags[2] = n >= 92 && n < 252;
      dflags[3] = n == 91;
      dflags[4] = n < 80 && (n % 2) == 1;
      dflags[5] = n == 0;
      dflags[6] = n == 252;
      dflags[7] = n >= 4;
      dflags[8] = n == 1;
      dflags[16:9] = n - 92;
      dflags[24:17] = n - 84;
      dflags[25] = n >= 80 && n < 90;
      dflags[29:26] = n - 80;
    end
  endfunction
  function [3:0] lflags(input integer n);
    begin
      lflags[0] = n < 144;
      lflags[1] = n == 144;
      lflags[2] = n == 153;
      lflags[3] = n == 0;
    end
  endfunction
  reg [29:0] drom [0:511];
  reg [3:0] lrom [0:255];
  integer i;
  initial begin
    for (i = 0; i < 512; i = i + 1) drom[i] = dflags(i);
    for (i = 0; i < 256; i = i + 1) lrom[i] = lflags(i);
  end
  assign d = drom[dot];
  assign l = lrom[line];
endmodule

// One of the ten sprites of a line. The OAM scan keeps `m`: {valid,
// behind-BG, palette, X flip, tile, row, X}; the slots stay sorted by X
// (ties in OAM order), which is the DMG's priority: `insert` puts `nw` in
// after every slot whose X is not larger (`le`), moving the later ones
// down. At the start of drawing, `load` gives the slot its row of pixels
// (`data`: high and low bit planes, the leftmost pixel in bit 0 of each).
module gb_obj_slot (input clk, input clear, input insert, input le_prev,
                    input [23:0] nw, input [23:0] prev, input load, input [15:0] data,
                    input [7:0] px8,
                    output [23:0] cur, output le, output hit, output [3:0] pix);
  reg [23:0] m;
  reg [15:0] bits;
  assign cur = m;
  assign le = m[23] & (m[7:0] <= nw[7:0]);
  always @(posedge clk) begin
    if (clear) m <= 24'd0;
    else if (insert & ~le) m <= le_prev ? nw : prev;
    if (load) bits <= data;
  end
  wire [7:0] dx = px8 - m[7:0];
  wire [15:0] sh = bits >> dx[2:0];             // one shift for both planes
  wire [1:0] col = {sh[8], sh[0]};
  assign hit = m[23] & (dx[7:3] == 5'd0) & (col != 2'd0);
  assign pix = {m[22:21], col};
endmodule

// The PPU: registers $FF40-$FF4B (but $FF46, the console's), video RAM,
// OAM, frame timing, the STAT and vertical-blank interrupts, and the pixel.
//
// A line is 456 dots: OAM scan (mode 2) in dots 0-79, drawing (mode 3) in
// 80-251, horizontal blank (mode 0) after; lines 144-153 are vertical
// blank (mode 1). Mode 3 is always 172 dots (the real one grows with
// sprites and scrolling), and pixel x of a line is put out at dot 92 + x.
//
// There is no pixel FIFO. Video RAM has a read port for each fetch, so a
// background or window pixel is computed in its own dot (tile number,
// then the tile row), with the scroll registers as they are in that dot.
// Sprites are found in mode 2, one OAM entry per two dots, into ten slots
// sorted by X; the first ten dots of mode 3 read their tile rows.
//
// Reset (sampled with `ce`) clears the registers, which turns the LCD off
// and with it everything else. `rw` is a CPU write of `wd` to register $FF40 + `ra`; `vram_we` and
// `oam_we` write the memories (the console qualifies all three with its
// clock enable and muxes OAM DMA into the OAM port).
module gb_ppu (input clk, input ce, input res,
               input [3:0] ra, input [7:0] wd, input rw,
               input [12:0] va, input vram_we, input [7:0] oa, input [7:0] od, input oam_we,
               output reg [7:0] rq, output [7:0] vram_q, output [7:0] oam_q,
               output irq_vblank, output irq_stat,
               output [1:0] colour, output hsync, output vsync);
  reg [7:0] lcdc, stat, scy, scx, lyc, bgp, obp0, obp1, wy, wx;
  wire [3:0] stat_en = stat[6:3];     // interrupt on LYC, mode 2, 1, 0
  reg [8:0] dot;
  reg [7:0] line, wline;
  reg wy_hit, stat_prev;
  // Video RAM as 16-bit words (a tile row's two bit planes are one word)
  // and OAM as 32-bit words (one sprite: Y, X, tile, attributes), so a
  // fetch is one read; the CPU's byte writes merge into the word.
  reg [15:0] vram [0:4095];
  reg [31:0] oam [0:39];

  wire on = lcdc[7];
  wire [29:0] d;
  wire [3:0] l;
  gb_ppu_decode dec (.dot(dot), .line(line), .d(d), .l(l));
  wire visible = on & l[0];

  // ── Registers. ─────────────────────────────────────────────────────
  always @(posedge clk) begin
    if (ce & res) begin
      lcdc <= 8'd0; scy <= 8'd0; scx <= 8'd0; lyc <= 8'd0; bgp <= 8'd0; obp0 <= 8'd0;
      obp1 <= 8'd0; wy <= 8'd0; wx <= 8'd0; stat <= 8'd0;
    end else begin
      // (One enable per register, each an AND with `rw`: on the ticks
      // between M-cycles `rw` is a constant 0 and they all fold away.)
      if (rw & (ra == 4'h0)) lcdc <= wd;
      if (rw & (ra == 4'h1)) stat <= wd;
      if (rw & (ra == 4'h2)) scy <= wd;
      if (rw & (ra == 4'h3)) scx <= wd;
      if (rw & (ra == 4'h5)) lyc <= wd;
      if (rw & (ra == 4'h7)) bgp <= wd;
      if (rw & (ra == 4'h8)) obp0 <= wd;
      if (rw & (ra == 4'h9)) obp1 <= wd;
      if (rw & (ra == 4'hA)) wy <= wd;
      if (rw & (ra == 4'hB)) wx <= wd;
    end
  end

  // ── Timing. ────────────────────────────────────────────────────────
  wire line_end = dot == 9'd455;
  always @(posedge clk) begin
    if (~on) begin
      dot <= 9'd0; line <= 8'd0;
    end else if (line_end) begin
      dot <= 9'd0; line <= l[2] ? 8'd0 : line + 8'd1;
    end else dot <= dot + 9'd1;
  end
  wire [1:0] mode = ~on ? 2'd0 : ~l[0] ? 2'd1 : d[0] ? 2'd2 : d[1] ? 2'd3 : 2'd0;
  wire [7:0] ly = (l[2] & d[7]) ? 8'd0 : line;      // line 153 reads 0 early
  wire lyc_eq = on & (ly == lyc);
  wire stat_line = (stat_en[3] & lyc_eq) | (stat_en[2] & (mode == 2'd2))
                 | (stat_en[1] & (mode == 2'd1)) | (stat_en[0] & on & (mode == 2'd0));
  always @(posedge clk) stat_prev <= stat_line;
  assign irq_stat = stat_line & ~stat_prev;
  assign irq_vblank = on & l[1] & d[5];

  always @* case (ra)
    4'h0: rq = lcdc;
    4'h1: rq = {1'b1, stat_en, lyc_eq, mode};
    4'h2: rq = scy;
    4'h3: rq = scx;
    4'h4: rq = ly;
    4'h5: rq = lyc;
    4'h7: rq = bgp;
    4'h8: rq = obp0;
    4'h9: rq = obp1;
    4'hA: rq = wy;
    4'hB: rq = wx;
    default: rq = 8'hFF;
  endcase

  // ── Memories. ──────────────────────────────────────────────────────
  wire [15:0] vword = vram[va[12:1]];
  wire [31:0] oword = oam[oa[7:2]];
  wire [31:0] omask = 32'hFF << {oa[1:0], 3'd0};
  // (Address and data are zeroed while nothing is written, so that the
  // CPU's bus is not live on the ticks between M-cycles.)
  wire [11:0] vwa = vram_we ? va[12:1] : 12'd0;
  wire [15:0] vwd = ~vram_we ? 16'd0 : va[0] ? {wd, vword[7:0]} : {vword[15:8], wd};
  wire [5:0] owa = oam_we ? oa[7:2] : 6'd0;
  wire [31:0] owd = oam_we ? (oword & ~omask) | ({od, od, od, od} & omask) : 32'd0;
  always @(posedge clk) begin
    if (vram_we) vram[vwa] <= vwd;
    if (oam_we) oam[owa] <= owd;
  end
  assign vram_q = va[0] ? vword[15:8] : vword[7:0];
  assign oam_q = oword >> {oa[1:0], 3'd0};

  // ── The window: it starts at the line that equals WY and then counts
  // its own lines, only those it is shown on. ─────────────────────────
  wire win_line = lcdc[5] & wy_hit;
  always @(posedge clk) begin
    if (~on | (l[3] & d[5])) begin
      wy_hit <= 1'b0; wline <= 8'd0;
    end else begin
      if (l[0] & d[8] & (line == wy)) wy_hit <= 1'b1;
      if (l[0] & d[6] & win_line & (wx < 8'd167)) wline <= wline + 8'd1;
    end
  end

  // ── Background and window pixel. ───────────────────────────────────
  wire [7:0] x = d[16:9];
  wire [7:0] x7 = x + 8'd7;
  wire win = win_line & (x7 >= wx);
  wire [7:0] bx = win ? x7 - wx : x + scx;
  wire [7:0] by = win ? wline : line + scy;
  wire [12:0] map_a = {2'b11, win ? lcdc[6] : lcdc[3], by[7:3], bx[7:3]};
  wire [15:0] mword = vram[map_a[12:1]];
  wire [7:0] tile = map_a[0] ? mword[15:8] : mword[7:0];
  wire [15:0] tword = vram[{~lcdc[4] & ~tile[7], tile, by[2:0]}];
  wire [7:0] tlo = tword[7:0], thi = tword[15:8];
  wire [2:0] tb = ~bx[2:0];
  wire [1:0] bgc = lcdc[0] ? {thi[tb], tlo[tb]} : 2'd0;

  // ── Sprites: the OAM scan in mode 2 (one entry per two dots) fills
  // the slots; the first ten dots of mode 3 read each slot's tile row,
  // with the object size as it is then. ─────────────────────────────
  wire [5:0] si = dot[6:1];
  wire [31:0] sword = oam[si];
  wire [7:0] oy = sword[7:0], ox = sword[15:8], ot = sword[23:16], oat = sword[31:24];
  wire [7:0] dy = line + 8'd16 - oy;
  wire [3:0] row = oat[6] ? ~dy[3:0] : dy[3:0];
  wire [23:0] nw = {1'b1, oat[7], oat[4], oat[5], ot, row, ox};
  wire [23:0] c0, c1, c2, c3, c4, c5, c6, c7, c8, c9;
  wire [9:0] le, hit;
  wire [3:0] p0, p1, p2, p3, p4, p5, p6, p7, p8, p9;
  wire clear = d[5] | ~on;
  wire insert = visible & d[4] & (dy < (lcdc[2] ? 8'd16 : 8'd8)) & ~c9[23];
  wire [7:0] px8 = d[24:17];
  wire [3:0] fk = d[29:26];
  reg [23:0] fm;                                // the slot being fetched
  always @* case (fk)
    4'd0: fm = c0;
    4'd1: fm = c1;
    4'd2: fm = c2;
    4'd3: fm = c3;
    4'd4: fm = c4;
    4'd5: fm = c5;
    4'd6: fm = c6;
    4'd7: fm = c7;
    4'd8: fm = c8;
    default: fm = c9;
  endcase
  wire [7:0] stile = lcdc[2] ? {fm[19:13], fm[11]} : fm[19:12];
  wire [15:0] fword = vram[{1'b0, stile, fm[10:8]}];
  function [7:0] mirror(input [7:0] v);
    mirror = {v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]};
  endfunction
  wire [15:0] fdata = fm[20] ? fword : {mirror(fword[15:8]), mirror(fword[7:0])};
  wire [9:0] ld = d[25] ? (10'd1 << fk) : 10'd0;
  gb_obj_slot s0 (clk, clear, insert, 1'b1, nw, 24'd0, ld[0], fdata, px8, c0, le[0], hit[0], p0);
  gb_obj_slot s1 (clk, clear, insert, le[0], nw, c0, ld[1], fdata, px8, c1, le[1], hit[1], p1);
  gb_obj_slot s2 (clk, clear, insert, le[1], nw, c1, ld[2], fdata, px8, c2, le[2], hit[2], p2);
  gb_obj_slot s3 (clk, clear, insert, le[2], nw, c2, ld[3], fdata, px8, c3, le[3], hit[3], p3);
  gb_obj_slot s4 (clk, clear, insert, le[3], nw, c3, ld[4], fdata, px8, c4, le[4], hit[4], p4);
  gb_obj_slot s5 (clk, clear, insert, le[4], nw, c4, ld[5], fdata, px8, c5, le[5], hit[5], p5);
  gb_obj_slot s6 (clk, clear, insert, le[5], nw, c5, ld[6], fdata, px8, c6, le[6], hit[6], p6);
  gb_obj_slot s7 (clk, clear, insert, le[6], nw, c6, ld[7], fdata, px8, c7, le[7], hit[7], p7);
  gb_obj_slot s8 (clk, clear, insert, le[7], nw, c7, ld[8], fdata, px8, c8, le[8], hit[8], p8);
  gb_obj_slot s9 (clk, clear, insert, le[8], nw, c8, ld[9], fdata, px8, c9, le[9], hit[9], p9);
  wire [3:0] op = hit[0] ? p0 : hit[1] ? p1 : hit[2] ? p2 : hit[3] ? p3 : hit[4] ? p4
                : hit[5] ? p5 : hit[6] ? p6 : hit[7] ? p7 : hit[8] ? p8 : p9;
  wire obj = lcdc[1] & (|hit) & ~(op[3] & (bgc != 2'd0));

  // ── The pixel, and the Screen's beam (Scanline mode, Gray palette:
  // 3 is white). Outside the picture the beam paints black. ───────────
  wire [7:0] pal = obj ? (op[2] ? obp1 : obp0) : lcdc[0] ? bgp : 8'd0;
  wire [1:0] pc = obj ? op[1:0] : bgc;
  wire [1:0] shade = {pal[{pc, 1'b1}], pal[{pc, 1'b0}]};
  assign colour = (visible & d[2]) ? ~shade : 2'd0;
  wire sync = visible & d[3];
  assign vsync = sync & l[3];
  assign hsync = sync & ~l[3];
endmodule

// The console: CPU, PPU, timer, joypad, serial port, interrupt flags, OAM
// DMA, work RAM, high RAM and the start-up ROM, with the cartridge bus,
// the buttons and the video signal as ports.
//
// `res` (the reset button) is sampled with `ce`: hold it for an M-cycle.
// `keys`: bit 0 right, 1 left, 2 up, 3 down, 4 A, 5 B, 6 Select, 7 Start.
// `cart_wr` is a write of `cart_d` at `cart_a` ($0000-$7FFF: the mapper's
// registers; $A000-$BFFF: its RAM), already qualified with `ce`; `cart_q`
// is what the cartridge reads there.
// `ser_stb` marks the tick a serial transfer of `ser_byte` starts (a
// printer on the link cable: test ROMs report through it).
//
// Start-up: instead of Nintendo's boot ROM, 256 bytes of our own at
// $0000 set the registers and I/O as that ROM leaves them and fall into
// the cartridge at $0100 by writing $FF50.
module gameboy (input clk, input ce, input ce_mid, input res, input [7:0] keys, input [7:0] cart_q,
                output [15:0] cart_a, output [7:0] cart_d, output cart_wr,
                output [1:0] colour, output hsync, output vsync,
                output [7:0] ser_byte, output ser_stb,
                output signed [9:0] snd_l, output signed [9:0] snd_r);
  wire [15:0] ca;
  wire [7:0] cdo;
  wire cwr, crd, sync;
  wire [4:0] iack;
  reg [7:0] cdi;
  reg [4:0] iflag;
  reg [7:0] ie;
  wire [4:0] req;                     // interrupts requested in this tick
  sm83 cpu (.clk(clk), .ce(ce), .res(res), .din(cdi), .irq(ie[4:0] & (iflag | req)), .addr(ca),
            .dout(cdo), .wr(cwr), .rd(crd), .sync(sync), .iack(iack));

  // ── OAM DMA: a write of page P to $FF46, one idle cycle, then 160
  // cycles that each copy a byte of $PP00.. into OAM. There are two
  // buses, the external one (cartridge and work RAM) and video RAM's;
  // while the DMA runs, the one its source is on carries its address, so
  // a CPU read there gets the DMA's byte and a CPU write is lost. The
  // other bus, and $FF00-$FFFF, work as usual; OAM reads $FF. ─────────
  reg dma_req, dma_act;
  reg [7:0] dma_src, dma_i;
  wire io_page = ca[15:8] == 8'hFF;
  wire [7:0] dma_page = (dma_src[7:5] == 3'b111) ? {3'b110, dma_src[4:0]} : dma_src;
  wire dma_vram = dma_page[7:5] == 3'b100;
  wire dma_ext = dma_act & ~dma_vram;
  wire dma_vid = dma_act & dma_vram;
  wire [15:0] ma = dma_ext ? {dma_page, dma_i} : ca;       // the external bus
  wire [12:0] va = dma_vid ? {dma_page[4:0], dma_i} : ca[12:0];
  wire c_vram = ca[15:13] == 3'b100;
  wire c_oam = ca[15:8] == 8'hFE;
  wire mwr = ce & cwr & ~dma_ext & ~io_page & ~c_vram & ~c_oam;
  wire wio = ce & cwr & io_page;
  wire [7:0] io = ca[7:0];
  wire w_dma = wio & (io == 8'h46);
  always @(posedge clk) begin
    if (ce & res) begin
      dma_req <= 1'b0; dma_act <= 1'b0; dma_src <= 8'd0; dma_i <= 8'd0;
    end else if (ce) begin
      dma_req <= w_dma;
      if (w_dma) dma_src <= cdo;
      if (dma_req) begin dma_act <= 1'b1; dma_i <= 8'd0; end
      else if (dma_act) begin
        dma_i <= dma_i + 8'd1;
        if (dma_i == 8'd159) dma_act <= 1'b0;
      end
    end
  end

  // ── The memory bus. ────────────────────────────────────────────────
  wire s_rom = ~ma[15];
  wire s_xram = ma[15:13] == 3'b101;
  wire s_wram = (ma[15:14] == 2'b11) & (ma[15:9] != 7'b1111111);
  reg boot_off;
  reg [7:0] boot [0:255];
  reg [7:0] wram [0:8191];
  reg [7:0] hram [0:255];
  wire [7:0] vram_q, oam_q, ppu_q;
  wire oam_cpu = ce & cwr & c_oam & (ca[7:0] < 8'hA0);
  wire wram_we = mwr & s_wram;
  wire [12:0] wram_wa = wram_we ? ma[12:0] : 13'd0;
  wire [7:0] wram_wd = wram_we ? cdo : 8'd0;
  wire [7:0] hram_wa = wio ? io : 8'd0;
  wire [7:0] hram_wd = wio ? cdo : 8'd0;
  always @(posedge clk) begin
    if (wram_we) wram[wram_wa] <= wram_wd;
    if (wio) hram[hram_wa] <= hram_wd;
    if (ce & res) boot_off <= 1'b0;
    else if (wio & (io == 8'h50) & cdo[0]) boot_off <= 1'b1;
  end
  assign cart_a = ma;
  assign cart_d = cdo;
  assign cart_wr = mwr & (s_rom | s_xram);
  reg [7:0] mq;                                  // what the external bus reads
  always @* begin
    if (s_rom) mq = (~boot_off & (ma[14:8] == 7'd0)) ? boot[ma[7:0]] : cart_q;
    else if (s_xram) mq = cart_q;
    else if (s_wram) mq = wram[ma[12:0]];
    else mq = 8'hFF;
  end

  // ── The PPU. ───────────────────────────────────────────────────────
  wire vbl_irq, stat_irq;
  gb_ppu ppu (.clk(clk), .ce(ce), .res(res), .ra(io[3:0]), .wd(cdo), .rw(wio & (io[7:4] == 4'h4)),
              .va(va), .vram_we(ce & cwr & c_vram & ~dma_vid),
              .oa(dma_act ? dma_i : ca[7:0]), .od(dma_act ? (dma_vram ? vram_q : mq) : cdo),
              .oam_we(dma_act ? ce : oam_cpu),
              .rq(ppu_q), .vram_q(vram_q), .oam_q(oam_q),
              .irq_vblank(vbl_irq), .irq_stat(stat_irq),
              .colour(colour), .hsync(hsync), .vsync(vsync));

  // ── Timer. ─────────────────────────────────────────────────────────
  wire [7:0] div, tima, tma;
  wire [2:0] tac;
  wire tim_irq, fs_edge;
  gb_timer timer (.clk(clk), .ce(ce), .res(res), .d(cdo),
                  .w_div(wio & (io == 8'h04)), .w_tima(wio & (io == 8'h05)),
                  .w_tma(wio & (io == 8'h06)), .w_tac(wio & (io == 8'h07)),
                  .div(div), .tima_q(tima), .tma_q(tma), .tac_q(tac), .irq(tim_irq), .fs_edge(fs_edge));

  // ── Sound: $FF10-$FF3F. ────────────────────────────────────────────
  wire [7:0] apu_q;
  gb_apu apu (.clk(clk), .ce(ce), .half(ce_mid), .res(res), .a(io), .d(cdo),
              .we(wio & (io[7:6] == 2'b00) & (io[5:4] != 2'b00)), .fs_edge(fs_edge),
              .q(apu_q), .left(snd_l), .right(snd_r));

  // ── Joypad: P1 bits 5 and 4 (low) select the action and the direction
  // keys; a selected key going down requests the interrupt. ───────────
  reg [1:0] p1sel;
  reg [3:0] low_prev;
  wire [3:0] low = ~((p1sel[0] ? 4'd0 : keys[3:0]) | (p1sel[1] ? 4'd0 : keys[7:4]));
  wire joy_irq = |(low_prev & ~low);
  always @(posedge clk) begin
    if (ce & res) begin p1sel <= 2'd0; low_prev <= 4'hF; end
    else if (ce) begin
      low_prev <= low;
      if (wio & (io == 8'h00)) p1sel <= cdo[5:4];
    end
  end

  // ── Serial port: with the internal clock a byte takes 1024 M-cycles;
  // nothing is connected, so $FF comes back. ──────────────────────────
  reg [7:0] sb;
  reg sc7, sc0;
  reg [9:0] scnt;
  wire w_sc = wio & (io == 8'h02);
  wire ser_done = sc7 & sc0 & (scnt == 10'd1023);
  always @(posedge clk) begin
    if (ce & res) begin sb <= 8'd0; sc7 <= 1'b0; sc0 <= 1'b0; scnt <= 10'd0; end
    else if (ce) begin
      if (wio & (io == 8'h01)) sb <= cdo;
      if (w_sc) begin sc7 <= cdo[7]; sc0 <= cdo[0]; scnt <= 10'd0; end
      else if (sc7 & sc0) begin
        scnt <= scnt + 10'd1;
        if (ser_done) begin sc7 <= 1'b0; sb <= 8'hFF; end
      end
    end
  end
  assign ser_byte = sb;
  assign ser_stb = w_sc & cdo[7];

  // ── Interrupt flags and enables. ───────────────────────────────────
  assign req = {ce & joy_irq, ce & ser_done, ce & tim_irq, stat_irq, vbl_irq};
  wire w_if = wio & (io == 8'h0F);
  always @(posedge clk) begin
    if (ce & res) begin iflag <= 5'd0; ie <= 8'd0; end
    else begin
      iflag <= ((w_if ? cdo[4:0] : iflag) | req) & ~(ce ? iack : 5'd0);
      if (wio & (io == 8'hFF)) ie <= cdo;
    end
  end

  // ── What the CPU reads. ────────────────────────────────────────────
  reg [7:0] ioq;
  always @* casez (io)
    8'h00: ioq = {2'b11, p1sel, low};
    8'h01: ioq = sb;
    8'h02: ioq = {sc7, 6'h3F, sc0};
    8'h04: ioq = div;
    8'h05: ioq = tima;
    8'h06: ioq = tma;
    8'h07: ioq = {5'h1F, tac};
    8'h0F: ioq = {3'b111, iflag | req};
    8'h46: ioq = dma_src;
    8'h4?: ioq = ppu_q;
    8'hFF: ioq = ie;
    8'b0001_????, 8'b001?_????: ioq = apu_q;
    8'b1???_????: ioq = hram[io];
    default: ioq = 8'hFF;
  endcase
  always @* begin
    if (io_page) cdi = ioq;
    else if (c_oam) cdi = dma_act ? 8'hFF : (ca[7:0] < 8'hA0) ? oam_q : 8'h00;
    else if (c_vram) cdi = vram_q;
    else cdi = mq;
  end

  // ── The start-up ROM (ours, not Nintendo's): registers and I/O as the
  // DMG's boot ROM leaves them, then $FF50. ───────────────────────────
  integer i;
  initial begin
    for (i = 0; i < 256; i = i + 1) boot[i] = 8'h00;
    boot[0] = 8'h31; boot[1] = 8'hFE; boot[2] = 8'hFF;      // LD SP,$FFFE
    boot[3] = 8'h3E; boot[4] = 8'h91; boot[5] = 8'hE0; boot[6] = 8'h40;    // LCDC = $91
    boot[7] = 8'h3E; boot[8] = 8'hFC; boot[9] = 8'hE0; boot[10] = 8'h47;   // BGP = $FC
    boot[11] = 8'h3E; boot[12] = 8'h01; boot[13] = 8'hE0; boot[14] = 8'h0F; // IF = $E1
    boot[15] = 8'h01; boot[16] = 8'hB0; boot[17] = 8'h01;   // LD BC,$01B0
    boot[18] = 8'hC5; boot[19] = 8'hF1;                     // PUSH BC; POP AF: A=$01 F=$B0
    boot[20] = 8'h01; boot[21] = 8'h13; boot[22] = 8'h00;   // LD BC,$0013
    boot[23] = 8'h11; boot[24] = 8'hD8; boot[25] = 8'h00;   // LD DE,$00D8
    boot[26] = 8'h21; boot[27] = 8'h4D; boot[28] = 8'h01;   // LD HL,$014D
    boot[29] = 8'hC3; boot[30] = 8'hFE; boot[31] = 8'h00;   // JP $00FE
    boot[254] = 8'hE0; boot[255] = 8'h50;                   // LDH ($50),A: the ROM goes away
  end
endmodule
