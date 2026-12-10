// The reference DMA unit of the 2A03: OAM DMA ($4014) and the DMC's sample
// fetches, which halt the CPU and take the bus. The rules are those of the
// model (`nes/model/nesrun.py`, `Machine._dma`), which are the chip's
// (nesdev wiki, "DMA"):
//
// * A request (`nh`, need halt) stalls the CPU at its next read cycle (`rdy`
//   is low; a write cycle goes on). That stalled cycle is the *halt cycle*:
//   the read is repeated and its side effects happen.
// * Then, while a DMA is pending (`run`), each cycle is a get cycle (APU
//   phase 0) or a put cycle. On a get cycle: the DMC's read if it has had its
//   halt and dummy cycles, else the next OAM byte read, else a dummy read; on
//   a put cycle: the OAM write if a byte was read, else an alignment read.
//   Dummy and alignment reads repeat the CPU's read address (with its side
//   effects, except on $4016/$4017, where only the halt cycle reaches the
//   pad: `nopad`). OAM DMA is 256 read/write pairs, so 513 or 514 cycles; a
//   DMC fetch in its middle takes a get cycle and so costs 2 more.
// * When the CPU was halted on a read of $4000-$401F, the unit's reads also
//   reach the internal registers at the same low address: $4015 is read
//   (`int15`: it clears the frame IRQ flag), a pad register is read unless
//   the last read was the same register (`intpad`), and the byte read is
//   replaced by or merged with their value (`rdv`).
//
// One tick is one PPU dot, `ce` the CPU cycle. `want` and `stop` are the
// DMC's pulses (valid in the `ce` tick, as the model's `_tick` sees them):
// a request to fetch a byte, and the cancelling of one.
module dma_ref (input clk, input ce, input res, input phase,
                input [15:0] cpu_addr, input cpu_rw, input [7:0] cpu_dout, input [7:0] din,
                input want, input stop, input [14:0] dmc_addr,
                input [7:0] status, input pad_bit, input [7:0] latch,
                output own, output [15:0] addr, output rw, output [7:0] dout, output rdy,
                output got, output [7:0] data, output nopad, output int15, output intpad);
  reg sprite, nh, nd, dr, ab, run, hint, hquiet, pint;
  reg [7:0] page, val;
  reg [8:0] cnt;
  reg [4:0] plo;
  wire get = ~phase;
  // what this cycle is
  wire halt_cyc = ce & nh & ~run & cpu_rw;
  wire dmc_ready = dr & ~nh & ~nd;
  wire dmcr = run & get & dmc_ready;
  wire sprr = run & get & ~dmc_ready & sprite;
  wire sprw = run & ~get & sprite & cnt[0];
  wire dum = run & ~dmcr & ~sprr & ~sprw;
  assign own = dmcr | sprr | sprw;
  assign addr = dmcr ? {1'b1, dmc_addr} : sprr ? {page, cnt[8:1]} : 16'h2004;
  assign rw = ~sprw;
  assign dout = val;
  assign rdy = ~(nh | run);
  // the internal-register quirk of a read by the unit
  wire [4:0] ia = addr[4:0];
  wire rd_cyc = dmcr | sprr;
  wire is15 = hint & rd_cyc & (ia == 5'h15);
  wire ispad = hint & rd_cyc & (ia[4:1] == 4'hB);                // $4016, $4017
  wire same = pint & (plo == ia);                                  // the last read was this register
  assign int15 = ce & is15;
  assign intpad = ce & ispad & ~same & ~ia[0];                     // only pad 1 is there
  wire [7:0] merged = {din[7:5], (same ? latch[4:0] : {4'd0, pad_bit & ~ia[0]}) & din[4:0]};
  wire [7:0] rdv = is15 ? status : ispad ? merged : din;
  assign data = rdv;
  assign got = ce & dmcr;
  // the pad is left alone by repeated reads of its register
  wire quiet = cpu_addr[15:1] == 15'h200B;
  wire halt_int = cpu_addr[15:5] == 11'h200;
  wire skip_first = halt_int & quiet & dr & (dmc_addr[4:0] == cpu_addr[4:0]);
  assign nopad = ce & ((halt_cyc & (skip_first | (ab & quiet))) | (dum & hquiet));
  // next state, in the order of the model: the cycle's own change (a $4014
  // write, the halt, the flags `process` clears), the DMC's pulses, the end
  wire start4014 = ce & ~cpu_rw & (cpu_addr == 16'h4014) & ~run;
  wire proc_ab = ce & run & ab;
  wire proc_nh = ce & run & ~ab & nh;
  wire proc_nd = ce & run & ~ab & ~nh & nd;
  // after the cycle's own change
  wire s_sprite = start4014 | sprite;
  wire s_nh = (start4014 | nh) & ~halt_cyc & ~proc_ab & ~proc_nh;
  wire s_nd = nd & ~proc_ab & ~proc_nd;
  wire s_dr = dr & ~proc_ab;
  wire s_ab = ab & ~proc_ab;
  // the DMC's pulses (a request sets all three flags; a cancel before the halt
  // clears them, after it aborts)
  wire p_dr = want | s_dr, p_nd = want | s_nd, p_nh = want | s_nh;
  wire c_all = stop & p_dr & p_nh;
  wire c_ab = stop & p_dr & ~p_nh;
  wire t_dr = p_dr & ~c_all, t_nd = p_nd & ~c_all, t_nh = p_nh & ~c_all, t_ab = s_ab | c_ab;
  // the halt cycle's abort check, and the end of a DMC read
  wire halt_ab = halt_cyc & t_ab;
  wire f_dr = (t_dr & ~dmcr & ~halt_ab);
  wire f_ab = t_ab & ~dmcr & ~halt_ab;
  wire f_nd = t_nd & ~(halt_ab & ~s_sprite);
  wire sprite_end = sprw & (cnt == 9'h1FF);
  wire f_sprite = s_sprite & ~sprite_end;
  // the unit runs on while a DMC fetch or the OAM copy is pending
  wire run_n = res ? 1'b0 : (halt_cyc | run) ? (f_dr | f_sprite) : 1'b0;
  always @(posedge clk) if (ce) begin
    if (res) begin
      sprite <= 1'b0; nh <= 1'b0; nd <= 1'b0; dr <= 1'b0; ab <= 1'b0; run <= 1'b0;
    end else begin
      sprite <= f_sprite;
      nh <= t_nh;
      nd <= f_nd;
      dr <= f_dr;
      ab <= f_ab;
      run <= run_n;
    end
    if (start4014) begin page <= cpu_dout; cnt <= 9'd0; end
    else if (sprr | sprw) cnt <= cnt + 9'd1;
    if (sprr) val <= rdv;
    if (halt_cyc) begin
      hint <= halt_int;
      hquiet <= quiet;
      pint <= halt_int;
      plo <= cpu_addr[4:0];
    end else if (rd_cyc) begin
      pint <= hint;
      plo <= ia;
    end
  end
endmodule
