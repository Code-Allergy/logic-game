#!/bin/sh
# Fetch the public test ROMs the blargg suite configs in nes/tests/blargg
# use, from christopherpow/nes-test-roms, into nes/roms/ (gitignored: they
# are never committed), keeping the repository's paths. Already fetched
# files are skipped. Needs only curl.
#
#   sh nes/tests/fetch_roms.sh            # every ROM below
#   sh nes/tests/fetch_roms.sh apu_test   # the ones under a path prefix
#
# The mapper-0 configs are then (re)generated with nes/gen/blargg_configs.py
# (nes/tests/README.md).
set -e
cd "$(dirname "$0")/../roms" 2>/dev/null || { mkdir -p "$(dirname "$0")/../roms" && cd "$(dirname "$0")/../roms"; }
BASE=https://raw.githubusercontent.com/christopherpow/nes-test-roms/master
ROMS="
other/nestest.nes other/nestest.log
instr_test-v5/rom_singles/01-basics.nes instr_test-v5/rom_singles/02-implied.nes
instr_test-v5/rom_singles/03-immediate.nes instr_test-v5/rom_singles/04-zero_page.nes
instr_test-v5/rom_singles/05-zp_xy.nes instr_test-v5/rom_singles/06-absolute.nes
instr_test-v5/rom_singles/07-abs_xy.nes instr_test-v5/rom_singles/08-ind_x.nes
instr_test-v5/rom_singles/09-ind_y.nes instr_test-v5/rom_singles/10-branches.nes
instr_test-v5/rom_singles/11-stack.nes instr_test-v5/rom_singles/12-jmp_jsr.nes
instr_test-v5/rom_singles/13-rts.nes instr_test-v5/rom_singles/14-rti.nes
instr_test-v5/rom_singles/15-brk.nes instr_test-v5/rom_singles/16-special.nes
instr_misc/rom_singles/01-abs_x_wrap.nes instr_misc/rom_singles/02-branch_wrap.nes
instr_misc/rom_singles/03-dummy_reads.nes instr_misc/rom_singles/04-dummy_reads_apu.nes
instr_timing/rom_singles/1-instr_timing.nes instr_timing/rom_singles/2-branch_timing.nes
cpu_interrupts_v2/rom_singles/1-cli_latency.nes cpu_interrupts_v2/rom_singles/2-nmi_and_brk.nes
cpu_interrupts_v2/rom_singles/3-nmi_and_irq.nes cpu_interrupts_v2/rom_singles/4-irq_and_dma.nes
cpu_interrupts_v2/rom_singles/5-branch_delays_irq.nes
cpu_exec_space/test_cpu_exec_space_apu.nes
apu_test/rom_singles/1-len_ctr.nes apu_test/rom_singles/2-len_table.nes
apu_test/rom_singles/3-irq_flag.nes apu_test/rom_singles/4-jitter.nes
apu_test/rom_singles/5-len_timing.nes apu_test/rom_singles/6-irq_flag_timing.nes
apu_test/rom_singles/7-dmc_basics.nes apu_test/rom_singles/8-dmc_rates.nes
dmc_dma_during_read4/dma_2007_read.nes dmc_dma_during_read4/dma_2007_write.nes
dmc_dma_during_read4/dma_4016_read.nes dmc_dma_during_read4/double_2007_read.nes
dmc_dma_during_read4/read_write_2007.nes
sprdma_and_dmc_dma/sprdma_and_dmc_dma.nes sprdma_and_dmc_dma/sprdma_and_dmc_dma_512.nes
"
for f in $ROMS; do
  case "$f" in "${1:-}"*) ;; *) continue ;; esac
  [ -s "$f" ] && continue
  mkdir -p "$(dirname "$f")"
  curl -fsSL -o "$f" "$BASE/$f" || { echo "could not fetch $f" >&2; rm -f "$f"; }
done
