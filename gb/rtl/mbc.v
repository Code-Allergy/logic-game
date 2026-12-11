// Cartridge mappers. Each is the logic of a cartridge chip
// (gb/gen/console.py adds the ROM, the RAM and the two mask ROMs): the
// same ports for every board, so the chips are interchangeable.
//
//   a, d, wr:  the console's cartridge bus; `wr` is one tick per write
//   rom_mask:  ROM bank count - 1 (banks are 16 KiB)
//   ram_mask:  RAM bank count - 1 (banks are 8 KiB); bit 7 set: no RAM,
//              $A000-$BFFF reads $FF and ignores writes whatever the enable
//   rom_q, ram_q: what the memories read at rom_a and ram_a
//   q:         what the console reads ($FF where nothing answers)

// MBC1: up to 2 MiB of ROM (125 banks) and 32 KiB of RAM. The 2-bit
// register is the upper ROM bank bits, and in mode 1 also the RAM bank
// and the bank seen at $0000-$3FFF.
module gb_mbc1 (input clk, input res, input [15:0] a, input [7:0] d, input wr,
                input [7:0] rom_mask, input [7:0] ram_mask, input [7:0] rom_q, input [7:0] ram_q,
                output [20:0] rom_a, output [16:0] ram_a, output ram_we, output [7:0] q);
  reg ram_en, mode;
  reg [4:0] bank1;
  reg [1:0] bank2;
  always @(posedge clk) begin
    if (res) begin ram_en <= 1'b0; mode <= 1'b0; bank1 <= 5'd0; bank2 <= 2'd0; end
    else if (wr & ~a[15]) case (a[14:13])
      2'd0: ram_en <= d[3:0] == 4'hA;
      2'd1: bank1 <= d[4:0];
      2'd2: bank2 <= d[1:0];
      default: mode <= d[0];
    endcase
  end
  wire [4:0] b1 = (bank1 == 5'd0) ? 5'd1 : bank1;
  wire [6:0] bank = a[14] ? {bank2, b1} : mode ? {bank2, 5'd0} : 7'd0;
  assign rom_a = {bank & rom_mask[6:0], a[13:0]};
  assign ram_a = {2'd0, (mode ? bank2 : 2'd0) & ram_mask[1:0], a[12:0]};
  wire s_ram = (a[15:13] == 3'b101) & ~ram_mask[7];
  assign ram_we = wr & s_ram & ram_en;
  assign q = ~a[15] ? rom_q : (s_ram & ram_en) ? ram_q : 8'hFF;
endmodule

// MBC3 without the real-time clock: 2 MiB of ROM (7-bit bank, 0 reads as
// 1), 32 KiB of RAM. Selecting a clock register ($08-$0C) reads $FF.
module gb_mbc3 (input clk, input res, input [15:0] a, input [7:0] d, input wr,
                input [7:0] rom_mask, input [7:0] ram_mask, input [7:0] rom_q, input [7:0] ram_q,
                output [20:0] rom_a, output [16:0] ram_a, output ram_we, output [7:0] q);
  reg ram_en;
  reg [6:0] bank;
  reg [3:0] rsel;
  always @(posedge clk) begin
    if (res) begin ram_en <= 1'b0; bank <= 7'd0; rsel <= 4'd0; end
    else if (wr & ~a[15]) case (a[14:13])
      2'd0: ram_en <= d[3:0] == 4'hA;
      2'd1: bank <= d[6:0];
      2'd2: rsel <= d[3:0];
      default: ;
    endcase
  end
  wire [6:0] b = (bank == 7'd0) ? 7'd1 : bank;
  assign rom_a = {(a[14] ? b : 7'd0) & rom_mask[6:0], a[13:0]};
  assign ram_a = {2'd0, rsel[1:0] & ram_mask[1:0], a[12:0]};
  wire s_ram = (a[15:13] == 3'b101) & ram_en & ~rsel[3] & ~ram_mask[7];
  assign ram_we = wr & s_ram;
  assign q = ~a[15] ? rom_q : s_ram ? ram_q : 8'hFF;
endmodule

// MBC5: a 9-bit ROM bank (bank 0 is bank 0; this chip's ROM is at most
// 2 MiB, so 7 bits are kept), 128 KiB of RAM in 16 banks.
module gb_mbc5 (input clk, input res, input [15:0] a, input [7:0] d, input wr,
                input [7:0] rom_mask, input [7:0] ram_mask, input [7:0] rom_q, input [7:0] ram_q,
                output [20:0] rom_a, output [16:0] ram_a, output ram_we, output [7:0] q);
  reg ram_en;
  reg [7:0] bankx;                   // the bank, xor 1: power-on (0) is bank 1
  reg [3:0] rbank;
  wire [7:0] bank = bankx ^ 8'd1;
  always @(posedge clk) begin
    if (res) begin ram_en <= 1'b0; bankx <= 8'd0; rbank <= 4'd0; end
    else if (wr & ~a[15]) case (a[14:12])
      3'd0, 3'd1: ram_en <= d[3:0] == 4'hA;
      3'd2: bankx <= d ^ 8'd1;
      3'd4, 3'd5: rbank <= d[3:0];
      default: ;
    endcase
  end
  assign rom_a = {(a[14] ? bank[6:0] : 7'd0) & rom_mask[6:0], a[13:0]};
  assign ram_a = {rbank & ram_mask[3:0], a[12:0]};
  wire s_ram = (a[15:13] == 3'b101) & ram_en & ~ram_mask[7];
  assign ram_we = wr & s_ram;
  assign q = ~a[15] ? rom_q : s_ram ? ram_q : 8'hFF;
endmodule
