# Screenshots

1920 x 1080 captures of the game, made headless with the screenshot
example (`examples/screenshot.rs`) under Xvfb with Mesa's software
renderer (lavapipe), from branch `claude/release-prep`:

```sh
export GATEQUEST_DATA_DIR=$(mktemp -d)
shot() { xvfb-run -a -s "-screen 0 1920x1080x24" cargo run --example screenshot -- "$@" --size 1920x1080; }
shot cpu16          01-cpu16-of-gates.png       --fit
shot cpu_fibonacci  02-cpu-fibonacci.png        --fit --ticks 400
shot -              03-demo-map.png             --map --opened gates,universal,half_adder,full_adder,ripple_adder,decoder --level 4
shot -              04-challenge-check.png      --challenge full_adder --check
shot screen_text    05-screen-text.png          --fit --ticks 3000
shot traffic_light  06-traffic-light-night.png  --fit --night --ticks 40
shot counter        07-library-drawer.png       --fit --library
```

They are drafts for the store pages: good enough to place in a page
layout, worth retaking with a lived-in workspace (a circuit the player
built, the waveform view open) before publishing. See
[../images.md](../images.md#screenshots) for the shot list.

Note on 04: the challenge card covers the starter's input labels at this
size; a retake could move the view (`--at`) so the inputs show.
