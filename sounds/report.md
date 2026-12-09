# Sound report

Levels are dBFS. Loudness is the A-weighted RMS over the active part of the sound (not LUFS). Each picture is the waveform (blue, envelope in orange) above a log-frequency spectrogram (50 Hz to 20 kHz, colour from -90 to 0 dBFS).

| Sound | Class | Length | Peak | Loudness | Target | Warnings |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [ui_click](#ui_click) | ui_tick | 45 ms | -16.2 | -29.8 | -30 | 0 |
| [confirm](#confirm) | ui_confirm | 305 ms | -11.3 | -23.5 | -24 | 0 |
| [error](#error) | error | 350 ms | -6.0 | -22.0 | -22 | 0 |
| [preview](#preview) | ui_confirm | 220 ms | -11.6 | -23.7 | -24 | 0 |
| [wire_start](#wire_start) | ui_tick | 70 ms | -16.8 | -30.0 | -30 | 0 |
| [wire_snap](#wire_snap) | ui_confirm | 185 ms | -12.3 | -24.0 | -24 | 0 |
| [wire_cancel](#wire_cancel) | ui_tick | 70 ms | -17.5 | -30.0 | -30 | 0 |
| [wire_refused](#wire_refused) | ui_confirm | 160 ms | -4.6 | -26.5 | -24 | 0 |
| [wire_delete](#wire_delete) | circuit | 140 ms | -11.7 | -32.0 | -32 | 0 |
| [sim_run](#sim_run) | ui_confirm | 300 ms | -10.0 | -24.0 | -24 | 0 |
| [sim_pause](#sim_pause) | ui_confirm | 300 ms | -8.3 | -24.0 | -24 | 0 |
| [sim_step](#sim_step) | ui_tick | 40 ms | -6.7 | -30.0 | -30 | 0 |
| [sim_reset](#sim_reset) | ui_confirm | 280 ms | -10.3 | -24.0 | -24 | 0 |
| [input_on](#input_on) | ui_tick | 50 ms | -9.0 | -30.0 | -30 | 0 |
| [input_off](#input_off) | ui_tick | 50 ms | -7.4 | -30.0 | -30 | 0 |
| [part_place](#part_place) | ui_confirm | 70 ms | -5.8 | -24.0 | -24 | 0 |
| [part_pickup](#part_pickup) | ui_tick | 60 ms | -11.7 | -30.0 | -30 | 0 |
| [part_drop](#part_drop) | ui_tick | 60 ms | -12.8 | -30.0 | -30 | 0 |
| [part_delete](#part_delete) | ui_confirm | 130 ms | -4.0 | -24.9 | -24 | 0 |
| [part_delete_many](#part_delete_many) | ui_tick | 50 ms | -10.6 | -30.0 | -30 | 0 |
| [select](#select) | ui_tick | 40 ms | -18.7 | -30.0 | -30 | 0 |
| [box_select](#box_select) | ui_confirm | 100 ms | -12.2 | -24.0 | -24 | 0 |
| [copy](#copy) | ui_confirm | 110 ms | -12.5 | -24.0 | -24 | 0 |
| [paste](#paste) | ui_confirm | 130 ms | -12.4 | -24.0 | -24 | 0 |
| [undo](#undo) | ui_confirm | 100 ms | -13.0 | -24.0 | -24 | 0 |
| [redo](#redo) | ui_confirm | 100 ms | -11.3 | -24.0 | -24 | 0 |
| [undo_empty](#undo_empty) | ui_tick | 70 ms | -6.6 | -30.0 | -30 | 0 |
| [button_click](#button_click) | ui_tick | 50 ms | -6.3 | -30.0 | -30 | 0 |
| [button_hover](#button_hover) | ui_tick | 45 ms | -23.3 | -32.5 | -30 | 0 |
| [panel_open](#panel_open) | ui_confirm | 200 ms | -9.0 | -24.0 | -24 | 0 |
| [panel_close](#panel_close) | ui_confirm | 200 ms | -9.0 | -24.0 | -24 | 0 |
| [save_ok](#save_ok) | ui_confirm | 340 ms | -8.5 | -23.5 | -24 | 0 |
| [toast_error](#toast_error) | error | 400 ms | -5.4 | -21.9 | -22 | 0 |
| [toast_warning](#toast_warning) | ui_confirm | 210 ms | -5.7 | -24.0 | -24 | 0 |
| [title_appear](#title_appear) | reward | 1450 ms | -2.0 | -20.0 | -20 | 0 |
| [menu_hover](#menu_hover) | ui_tick | 50 ms | -22.6 | -32.5 | -30 | 0 |
| [menu_click](#menu_click) | ui_tick | 70 ms | -10.7 | -30.0 | -30 | 0 |
| [menu_back](#menu_back) | ui_tick | 70 ms | -8.0 | -29.9 | -30 | 0 |
| [start_transition](#start_transition) | reward | 800 ms | -8.0 | -20.0 | -20 | 0 |
| [slider_tick](#slider_tick) | ui_tick | 20 ms | -13.8 | -31.0 | -30 | 0 |
| [toggle_on](#toggle_on) | ui_tick | 50 ms | -9.5 | -30.0 | -30 | 0 |
| [toggle_off](#toggle_off) | ui_tick | 50 ms | -11.2 | -30.0 | -30 | 0 |
| [clock_tick](#clock_tick) | circuit | 40 ms | -14.3 | -33.2 | -32 | 0 |
| [clock_tock](#clock_tock) | circuit | 40 ms | -15.4 | -34.5 | -32 | 0 |
| [relay_chatter](#relay_chatter) | circuit | 14 ms | -19.6 | -33.5 | -32 | 0 |
| [check_pass](#check_pass) | reward | 920 ms | -5.8 | -20.8 | -20 | 0 |
| [check_fail](#check_fail) | reward | 570 ms | -4.9 | -22.6 | -20 | 0 |
| [title_ambience](#title_ambience) | ambient | 20000 ms | -13.8 | -38.0 | -38 | 0 |
| [editor_room_tone](#editor_room_tone) | ambient | 20000 ms | -14.3 | -38.0 | -38 | 0 |
| [ui_click.soft](#ui_clicksoft) | ui_tick | 45 ms | -17.1 | -29.2 | -30 | 0 |
| [ui_click.bright](#ui_clickbright) | ui_tick | 45 ms | -17.7 | -29.6 | -30 | 0 |
| [wire_start.chirp](#wire_startchirp) | ui_tick | 70 ms | -16.8 | -30.0 | -30 | 0 |
| [wire_start.tick](#wire_starttick) | ui_tick | 50 ms | -9.5 | -30.0 | -30 | 0 |
| [wire_start.pluck](#wire_startpluck) | ui_tick | 60 ms | -14.2 | -30.0 | -30 | 0 |
| [wire_snap.pair](#wire_snappair) | ui_confirm | 185 ms | -12.3 | -24.0 | -24 | 0 |
| [wire_snap.click](#wire_snapclick) | ui_confirm | 90 ms | -8.2 | -26.5 | -24 | 0 |
| [wire_snap.latch](#wire_snaplatch) | ui_confirm | 180 ms | -6.9 | -24.0 | -24 | 0 |
| [wire_cancel.fall](#wire_cancelfall) | ui_tick | 70 ms | -17.5 | -30.0 | -30 | 0 |
| [wire_cancel.puff](#wire_cancelpuff) | ui_tick | 70 ms | -12.5 | -30.0 | -30 | 0 |
| [wire_cancel.slack](#wire_cancelslack) | ui_tick | 70 ms | -10.2 | -30.0 | -30 | 0 |
| [wire_refused.dull](#wire_refuseddull) | ui_confirm | 160 ms | -4.6 | -26.5 | -24 | 0 |
| [wire_refused.thud](#wire_refusedthud) | ui_confirm | 140 ms | -3.5 | -26.5 | -24 | 0 |
| [wire_refused.bump](#wire_refusedbump) | ui_confirm | 210 ms | -4.5 | -26.5 | -24 | 0 |
| [wire_delete.sweep](#wire_deletesweep) | circuit | 130 ms | -20.8 | -32.0 | -32 | 0 |
| [wire_delete.swish](#wire_deleteswish) | circuit | 140 ms | -11.7 | -32.0 | -32 | 0 |
| [wire_delete.snip](#wire_deletesnip) | circuit | 80 ms | -12.3 | -32.0 | -32 | 0 |
| [sim_run.rise](#sim_runrise) | ui_confirm | 300 ms | -10.0 | -24.0 | -24 | 0 |
| [sim_pause.settle](#sim_pausesettle) | ui_confirm | 300 ms | -8.3 | -24.0 | -24 | 0 |
| [sim_run.relay](#sim_runrelay) | ui_confirm | 280 ms | -4.6 | -26.5 | -24 | 0 |
| [sim_pause.relay](#sim_pauserelay) | ui_confirm | 280 ms | -3.8 | -26.5 | -24 | 0 |
| [sim_run.chime](#sim_runchime) | ui_confirm | 300 ms | -8.9 | -24.0 | -24 | 0 |
| [sim_pause.chime](#sim_pausechime) | ui_confirm | 300 ms | -9.2 | -24.0 | -24 | 0 |
| [sim_step.blip](#sim_stepblip) | ui_tick | 35 ms | -18.8 | -30.0 | -30 | 0 |
| [sim_step.tock](#sim_steptock) | ui_tick | 40 ms | -6.7 | -30.0 | -30 | 0 |
| [sim_step.ratchet](#sim_stepratchet) | ui_tick | 30 ms | -15.2 | -30.0 | -30 | 0 |
| [sim_reset.drop](#sim_resetdrop) | ui_confirm | 280 ms | -10.3 | -24.0 | -24 | 0 |
| [sim_reset.thunk](#sim_resetthunk) | ui_confirm | 200 ms | -5.4 | -26.5 | -24 | 0 |
| [sim_reset.twin](#sim_resettwin) | ui_confirm | 300 ms | -8.5 | -24.0 | -24 | 0 |
| [input_on.blip](#input_onblip) | ui_tick | 72 ms | -17.9 | -30.0 | -30 | 0 |
| [input_off.blip](#input_offblip) | ui_tick | 72 ms | -15.8 | -30.0 | -30 | 0 |
| [input_on.click](#input_onclick) | ui_tick | 50 ms | -9.0 | -30.0 | -30 | 0 |
| [input_off.click](#input_offclick) | ui_tick | 50 ms | -7.4 | -30.0 | -30 | 0 |
| [input_on.toggle](#input_ontoggle) | ui_tick | 65 ms | -16.2 | -30.0 | -30 | 0 |
| [input_off.toggle](#input_offtoggle) | ui_tick | 65 ms | -14.8 | -30.0 | -30 | 0 |
| [part_place.chirp](#part_placechirp) | ui_confirm | 100 ms | -11.1 | -24.0 | -24 | 0 |
| [part_place.thunk](#part_placethunk) | ui_confirm | 120 ms | -4.0 | -25.5 | -24 | 0 |
| [part_place.tock](#part_placetock) | ui_confirm | 70 ms | -5.8 | -24.0 | -24 | 0 |
| [part_pickup.lift](#part_pickuplift) | ui_tick | 70 ms | -17.1 | -30.0 | -30 | 0 |
| [part_pickup.pluck](#part_pickuppluck) | ui_tick | 60 ms | -11.7 | -30.0 | -30 | 0 |
| [part_pickup.snap](#part_pickupsnap) | ui_tick | 50 ms | -15.3 | -30.0 | -30 | 0 |
| [part_drop.lift](#part_droplift) | ui_tick | 70 ms | -18.6 | -30.0 | -30 | 0 |
| [part_drop.pluck](#part_droppluck) | ui_tick | 60 ms | -12.8 | -30.0 | -30 | 0 |
| [part_drop.snap](#part_dropsnap) | ui_tick | 50 ms | -16.0 | -30.0 | -30 | 0 |
| [part_delete.fall](#part_deletefall) | ui_confirm | 120 ms | -11.3 | -24.0 | -24 | 0 |
| [part_delete.crumple](#part_deletecrumple) | ui_confirm | 130 ms | -4.0 | -24.9 | -24 | 0 |
| [part_delete.pop](#part_deletepop) | ui_confirm | 70 ms | -8.5 | -24.0 | -24 | 0 |
| [part_delete_many.hit](#part_delete_manyhit) | ui_tick | 50 ms | -10.6 | -30.0 | -30 | 0 |
| [part_delete_many.cascade](#part_delete_manycascade) | ui_confirm | 200 ms | -4.0 | -25.2 | -24 | 0 |
| [part_delete_many.cascade_clean](#part_delete_manycascade_clean) | ui_confirm | 200 ms | -9.7 | -24.0 | -24 | 0 |
| [select.tick](#selecttick) | ui_tick | 40 ms | -18.7 | -30.0 | -30 | 0 |
| [select.tap](#selecttap) | ui_tick | 50 ms | -10.6 | -30.0 | -30 | 0 |
| [select.click](#selectclick) | ui_tick | 30 ms | -17.1 | -30.0 | -30 | 0 |
| [box_select.sweep](#box_selectsweep) | ui_confirm | 100 ms | -12.2 | -24.0 | -24 | 0 |
| [box_select.swish](#box_selectswish) | ui_confirm | 120 ms | -8.1 | -24.0 | -24 | 0 |
| [box_select.chime](#box_selectchime) | ui_confirm | 140 ms | -12.3 | -24.0 | -24 | 0 |
| [copy.blips](#copyblips) | ui_confirm | 110 ms | -12.5 | -24.0 | -24 | 0 |
| [copy.ticks](#copyticks) | ui_confirm | 95 ms | -6.8 | -24.0 | -24 | 0 |
| [copy.snap](#copysnap) | ui_confirm | 95 ms | -10.0 | -24.0 | -24 | 0 |
| [paste.blips](#pasteblips) | ui_confirm | 130 ms | -12.4 | -24.0 | -24 | 0 |
| [paste.thump](#pastethump) | ui_confirm | 145 ms | -4.0 | -25.7 | -24 | 0 |
| [paste.snap](#pastesnap) | ui_confirm | 105 ms | -10.2 | -24.0 | -24 | 0 |
| [undo.sweep](#undosweep) | ui_confirm | 100 ms | -13.0 | -24.0 | -24 | 0 |
| [undo.whoosh](#undowhoosh) | ui_confirm | 90 ms | -7.9 | -24.0 | -24 | 0 |
| [undo.steps](#undosteps) | ui_confirm | 105 ms | -9.5 | -24.0 | -24 | 0 |
| [redo.sweep](#redosweep) | ui_confirm | 100 ms | -11.3 | -24.0 | -24 | 0 |
| [redo.whoosh](#redowhoosh) | ui_confirm | 90 ms | -8.1 | -24.0 | -24 | 0 |
| [redo.steps](#redosteps) | ui_confirm | 105 ms | -9.7 | -24.0 | -24 | 0 |
| [undo_empty.dull](#undo_emptydull) | ui_tick | 70 ms | -6.6 | -30.0 | -30 | 0 |
| [undo_empty.bump](#undo_emptybump) | ui_tick | 75 ms | -10.0 | -30.0 | -30 | 0 |
| [undo_empty.muffled](#undo_emptymuffled) | ui_tick | 70 ms | -9.5 | -30.0 | -30 | 0 |
| [button_click.sine](#button_clicksine) | ui_tick | 50 ms | -18.4 | -30.0 | -30 | 0 |
| [button_click.knock](#button_clickknock) | ui_tick | 50 ms | -6.3 | -30.0 | -30 | 0 |
| [button_click.chirp](#button_clickchirp) | ui_tick | 60 ms | -15.9 | -30.0 | -30 | 0 |
| [button_hover.sine](#button_hoversine) | ui_tick | 45 ms | -23.3 | -32.5 | -30 | 0 |
| [button_hover.air](#button_hoverair) | ui_tick | 50 ms | -19.2 | -32.5 | -30 | 0 |
| [panel_open.whoosh](#panel_openwhoosh) | ui_confirm | 200 ms | -9.0 | -24.0 | -24 | 0 |
| [panel_open.tick2](#panel_opentick2) | ui_tick | 65 ms | -14.0 | -30.0 | -30 | 0 |
| [panel_open.glide](#panel_openglide) | ui_confirm | 200 ms | -10.7 | -24.0 | -24 | 0 |
| [panel_close.whoosh](#panel_closewhoosh) | ui_confirm | 200 ms | -9.0 | -24.0 | -24 | 0 |
| [panel_close.tick2](#panel_closetick2) | ui_tick | 65 ms | -17.0 | -30.0 | -30 | 0 |
| [panel_close.glide](#panel_closeglide) | ui_confirm | 200 ms | -12.4 | -24.0 | -24 | 0 |
| [save_ok.chime](#save_okchime) | ui_confirm | 330 ms | -12.6 | -23.6 | -24 | 0 |
| [save_ok.warm](#save_okwarm) | ui_confirm | 340 ms | -8.5 | -23.5 | -24 | 0 |
| [save_ok.pat](#save_okpat) | ui_confirm | 350 ms | -4.4 | -24.0 | -24 | 0 |
| [toast_error.double](#toast_errordouble) | error | 430 ms | -3.9 | -22.0 | -22 | 0 |
| [toast_error.thud](#toast_errorthud) | error | 250 ms | -0.4 | -22.8 | -22 | 0 |
| [toast_error.minor](#toast_errorminor) | error | 400 ms | -5.4 | -21.9 | -22 | 0 |
| [toast_warning.ping](#toast_warningping) | ui_confirm | 340 ms | -10.8 | -24.0 | -24 | 0 |
| [toast_warning.tap](#toast_warningtap) | ui_confirm | 210 ms | -5.7 | -24.0 | -24 | 0 |
| [toast_warning.tri](#toast_warningtri) | ui_confirm | 340 ms | -8.4 | -23.1 | -24 | 0 |
| [title_appear.bloom](#title_appearbloom) | reward | 1450 ms | -2.0 | -20.0 | -20 | 0 |
| [title_appear.relay](#title_appearrelay) | reward | 1450 ms | -1.7 | -22.0 | -20 | 0 |
| [title_appear.rise](#title_appearrise) | reward | 1450 ms | -1.4 | -20.0 | -20 | 0 |
| [menu_hover.sine](#menu_hoversine) | ui_tick | 50 ms | -22.6 | -32.5 | -30 | 0 |
| [menu_hover.air](#menu_hoverair) | ui_tick | 60 ms | -18.5 | -32.5 | -30 | 0 |
| [menu_click.sine](#menu_clicksine) | ui_tick | 70 ms | -16.1 | -29.9 | -30 | 0 |
| [menu_click.wood](#menu_clickwood) | ui_tick | 70 ms | -10.7 | -30.0 | -30 | 0 |
| [menu_click.soft](#menu_clicksoft) | ui_tick | 75 ms | -14.4 | -30.0 | -30 | 0 |
| [menu_back.sine](#menu_backsine) | ui_tick | 70 ms | -16.9 | -30.0 | -30 | 0 |
| [menu_back.wood](#menu_backwood) | ui_tick | 70 ms | -8.0 | -29.9 | -30 | 0 |
| [menu_back.soft](#menu_backsoft) | ui_tick | 75 ms | -15.5 | -30.0 | -30 | 0 |
| [start_transition.sweep](#start_transitionsweep) | reward | 800 ms | -8.0 | -20.0 | -20 | 0 |
| [start_transition.steps](#start_transitionsteps) | reward | 880 ms | -6.7 | -20.0 | -20 | 0 |
| [start_transition.whoosh](#start_transitionwhoosh) | reward | 800 ms | -4.5 | -20.0 | -20 | 0 |
| [slider_tick.sine](#slider_ticksine) | ui_tick | 20 ms | -20.5 | -31.0 | -30 | 0 |
| [slider_tick.tick](#slider_ticktick) | ui_tick | 20 ms | -13.8 | -31.0 | -30 | 0 |
| [toggle_on.sine](#toggle_onsine) | ui_tick | 65 ms | -20.3 | -30.0 | -30 | 0 |
| [toggle_on.knock](#toggle_onknock) | ui_tick | 50 ms | -9.5 | -30.0 | -30 | 0 |
| [toggle_off.sine](#toggle_offsine) | ui_tick | 65 ms | -20.4 | -30.0 | -30 | 0 |
| [toggle_off.knock](#toggle_offknock) | ui_tick | 50 ms | -11.2 | -30.0 | -30 | 0 |
| [clock_tick.relay](#clock_tickrelay) | circuit | 40 ms | -14.3 | -33.2 | -32 | 0 |
| [clock_tick.clock](#clock_tickclock) | circuit | 35 ms | -13.1 | -24.3 | -32 | 1 |
| [clock_tick.wood](#clock_tickwood) | circuit | 40 ms | -12.9 | -27.7 | -32 | 1 |
| [clock_tock.relay](#clock_tockrelay) | circuit | 40 ms | -15.4 | -34.5 | -32 | 0 |
| [clock_tock.clock](#clock_tockclock) | circuit | 35 ms | -12.4 | -24.3 | -32 | 1 |
| [clock_tock.wood](#clock_tockwood) | circuit | 40 ms | -12.5 | -29.0 | -32 | 1 |
| [relay_chatter.relay](#relay_chatterrelay) | circuit | 14 ms | -19.6 | -33.5 | -32 | 0 |
| [relay_chatter.dry](#relay_chatterdry) | circuit | 10 ms | -17.3 | -30.5 | -32 | 1 |
| [check_pass.chime](#check_passchime) | reward | 920 ms | -5.8 | -20.8 | -20 | 0 |
| [check_pass.rise](#check_passrise) | reward | 1100 ms | -8.0 | -22.0 | -20 | 0 |
| [check_pass.fifth](#check_passfifth) | reward | 1040 ms | -6.0 | -21.7 | -20 | 0 |
| [check_fail.settle](#check_failsettle) | reward | 570 ms | -4.9 | -22.6 | -20 | 0 |
| [check_fail.hum](#check_failhum) | reward | 640 ms | -4.7 | -23.8 | -20 | 1 |
| [title_ambience.drone](#title_ambiencedrone) | ambient | 20000 ms | -13.8 | -38.0 | -38 | 0 |
| [title_ambience.warm](#title_ambiencewarm) | ambient | 20000 ms | -13.2 | -37.6 | -38 | 0 |
| [title_ambience.air](#title_ambienceair) | ambient | 20000 ms | -15.8 | -37.9 | -38 | 0 |
| [editor_room_tone.hvac](#editor_room_tonehvac) | ambient | 20000 ms | -14.3 | -38.0 | -38 | 0 |
| [editor_room_tone.distant](#editor_room_tonedistant) | ambient | 20000 ms | -13.1 | -38.0 | -38 | 0 |
| [editor_room_tone.hum](#editor_room_tonehum) | ambient | 20000 ms | -13.5 | -38.0 | -38 | 0 |

## Class targets

| Class | Loudness | Tolerance | Longest | Kept by Reduce sound |
| --- | ---: | ---: | ---: | --- |
| ui_tick | -30 dB | +-3 dB | 80 ms | no |
| ui_confirm | -24 dB | +-3 dB | 350 ms | yes |
| error | -22 dB | +-3 dB | 450 ms | yes |
| reward | -20 dB | +-3 dB | 1500 ms | no |
| circuit | -32 dB | +-3 dB | 250 ms | no |
| ambient | -38 dB | +-3 dB | 30000 ms | no |

## ui_click

Registered sound, interface bus. [ui_click.wav](ui_click.wav) · [ui_click.png](ui_click.png)

![ui_click](ui_click.png)

| Metric | Value |
| --- | --- |
| Length | 45.0 ms (1985 frames at 44100 Hz, mono) |
| Peak | -16.2 dBFS |
| RMS | -31.4 dBFS |
| Loudness (A-weighted RMS, active part) | -29.8 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -33.7 dBFS (bus gain -3.9 dB) |
| Crest factor | 15.2 dB |
| Attack (10 to 90% of peak) | 1.07 ms |
| Decay to -20 dB | 17.7 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2399 per second |
| Dominant frequency (start / middle / end) | 1414 Hz (F6) / 1246 Hz (D#6) / 1098 Hz (C#6) |
| Spectral centroid (start / middle / end) | 1478 Hz / 1295 Hz / 1143 Hz |
| Spectral rolloff 85% (start / middle / end) | 1475 Hz / 1303 Hz / 1152 Hz |
| Spectral flatness (start / middle / end) | 0.002 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.0% |
| Picture | 960 x 532 px, 0.055 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## confirm

Registered sound, interface bus. [confirm.wav](confirm.wav) · [confirm.png](confirm.png)

![confirm](confirm.png)

| Metric | Value |
| --- | --- |
| Length | 305.0 ms (13451 frames at 44100 Hz, mono) |
| Peak | -11.3 dBFS |
| RMS | -22.8 dBFS |
| Loudness (A-weighted RMS, active part) | -23.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -27.3 dBFS (bus gain -3.9 dB) |
| Crest factor | 11.6 dB |
| Attack (10 to 90% of peak) | 3.24 ms |
| Decay to -20 dB | 129.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1797 per second |
| Dominant frequency (start / middle / end) | 660 Hz (E5) / 990 Hz (B5) / 990 Hz (B5) |
| Spectral centroid (start / middle / end) | 665 Hz / 987 Hz / 991 Hz |
| Spectral rolloff 85% (start / middle / end) | 668 Hz / 996 Hz / 996 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.372 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## error

Registered sound, interface bus. [error.wav](error.wav) · [error.png](error.png)

![error](error.png)

| Metric | Value |
| --- | --- |
| Length | 350.0 ms (15435 frames at 44100 Hz, mono) |
| Peak | -6.0 dBFS |
| RMS | -14.3 dBFS |
| Loudness (A-weighted RMS, active part) | -22.0 dBFS |
| Class target | error: -22 dB +-3, at most 450 ms |
| Loudness in context (default bus volume) | -25.8 dBFS (bus gain -3.9 dB) |
| Crest factor | 8.4 dB |
| Attack (10 to 90% of peak) | 3.38 ms |
| Decay to -20 dB | 155.8 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 389 per second |
| Dominant frequency (start / middle / end) | 228 Hz (A#3) / 181 Hz (F#3) / 171 Hz (F3) |
| Spectral centroid (start / middle / end) | 320 Hz / 266 Hz / 254 Hz |
| Spectral rolloff 85% (start / middle / end) | 237 Hz / 194 Hz / 183 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.427 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## preview

Registered sound, interface bus. [preview.wav](preview.wav) · [preview.png](preview.png)

![preview](preview.png)

| Metric | Value |
| --- | --- |
| Length | 220.0 ms (9702 frames at 44100 Hz, mono) |
| Peak | -11.6 dBFS |
| RMS | -23.3 dBFS |
| Loudness (A-weighted RMS, active part) | -23.7 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -27.6 dBFS (bus gain -3.9 dB) |
| Crest factor | 11.7 dB |
| Attack (10 to 90% of peak) | 2.97 ms |
| Decay to -20 dB | 137.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1764 per second |
| Dominant frequency (start / middle / end) | 880 Hz (A5) / 880 Hz (A5) / 880 Hz (A5) |
| Spectral centroid (start / middle / end) | 881 Hz / 881 Hz / 881 Hz |
| Spectral rolloff 85% (start / middle / end) | 883 Hz / 883 Hz / 883 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.268 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## wire_start

Registered sound, circuit bus. [wire_start.wav](wire_start.wav) · [wire_start.png](wire_start.png)

![wire_start](wire_start.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -16.8 dBFS |
| RMS | -27.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 10.7 dB |
| Attack (10 to 90% of peak) | 2.00 ms |
| Decay to -20 dB | 50.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1257 per second |
| Dominant frequency (start / middle / end) | 552 Hz (C#5) / 626 Hz (D#5) / 709 Hz (F5) |
| Spectral centroid (start / middle / end) | 551 Hz / 624 Hz / 708 Hz |
| Spectral rolloff 85% (start / middle / end) | 581 Hz / 657 Hz / 732 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## wire_snap

Registered sound, circuit bus. [wire_snap.wav](wire_snap.wav) · [wire_snap.png](wire_snap.png)

![wire_snap](wire_snap.png)

| Metric | Value |
| --- | --- |
| Length | 185.0 ms (8159 frames at 44100 Hz, mono) |
| Peak | -12.3 dBFS |
| RMS | -24.0 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 11.7 dB |
| Attack (10 to 90% of peak) | 47.51 ms |
| Decay to -20 dB | 75.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2151 per second |
| Dominant frequency (start / middle / end) | 784 Hz (G5) / 1175 Hz (D6) / 1175 Hz (D6) |
| Spectral centroid (start / middle / end) | 857 Hz / 1171 Hz / 1175 Hz |
| Spectral rolloff 85% (start / middle / end) | 1141 Hz / 1184 Hz / 1184 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.226 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## wire_cancel

Registered sound, circuit bus. [wire_cancel.wav](wire_cancel.wav) · [wire_cancel.png](wire_cancel.png)

![wire_cancel](wire_cancel.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -17.5 dBFS |
| RMS | -27.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 10.2 dB |
| Attack (10 to 90% of peak) | 1.66 ms |
| Decay to -20 dB | 57.2 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1029 per second |
| Dominant frequency (start / middle / end) | 594 Hz (D5) / 509 Hz (C5) / 436 Hz (A4) |
| Spectral centroid (start / middle / end) | 596 Hz / 510 Hz / 437 Hz |
| Spectral rolloff 85% (start / middle / end) | 624 Hz / 538 Hz / 463 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## wire_refused

Registered sound, circuit bus. [wire_refused.wav](wire_refused.wav) · [wire_refused.png](wire_refused.png)

![wire_refused](wire_refused.png)

| Metric | Value |
| --- | --- |
| Length | 160.0 ms (7056 frames at 44100 Hz, mono) |
| Peak | -4.6 dBFS |
| RMS | -16.8 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -34.2 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.3 dB |
| Attack (10 to 90% of peak) | 3.65 ms |
| Decay to -20 dB | 106.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 375 per second |
| Dominant frequency (start / middle / end) | 194 Hz (G3) / 191 Hz (G3) / 187 Hz (F#3) |
| Spectral centroid (start / middle / end) | 218 Hz / 197 Hz / 187 Hz |
| Spectral rolloff 85% (start / middle / end) | 215 Hz / 205 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.1% |
| Picture | 960 x 532 px, 0.195 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## wire_delete

Registered sound, circuit bus. [wire_delete.wav](wire_delete.wav) · [wire_delete.png](wire_delete.png)

![wire_delete](wire_delete.png)

| Metric | Value |
| --- | --- |
| Length | 140.0 ms (6174 frames at 44100 Hz, mono) |
| Peak | -11.7 dBFS |
| RMS | -28.1 dBFS |
| Loudness (A-weighted RMS, active part) | -32.0 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -39.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 16.4 dB |
| Attack (10 to 90% of peak) | 1.79 ms |
| Decay to -20 dB | 64.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0008 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 8086 per second |
| Dominant frequency (start / middle / end) | 150 Hz (D3) / 127 Hz (C3) / 112 Hz (A2) |
| Spectral centroid (start / middle / end) | 1581 Hz / 1717 Hz / 2850 Hz |
| Spectral rolloff 85% (start / middle / end) | 2982 Hz / 3521 Hz / 6342 Hz |
| Spectral flatness (start / middle / end) | 0.097 / 0.105 / 0.187 |
| Energy above 12 kHz / below 60 Hz | 3.6% / 0.8% |
| Picture | 960 x 532 px, 0.171 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## sim_run

Registered sound, circuit bus. [sim_run.wav](sim_run.wav) · [sim_run.png](sim_run.png)

![sim_run](sim_run.png)

| Metric | Value |
| --- | --- |
| Length | 300.0 ms (13230 frames at 44100 Hz, mono) |
| Peak | -10.0 dBFS |
| RMS | -19.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 9.5 dB |
| Attack (10 to 90% of peak) | 162.20 ms |
| Decay to -20 dB | 91.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 753 per second |
| Dominant frequency (start / middle / end) | 300 Hz (D4) / 373 Hz (F#4) / 456 Hz (A#4) |
| Spectral centroid (start / middle / end) | 313 Hz / 388 Hz / 476 Hz |
| Spectral rolloff 85% (start / middle / end) | 318 Hz / 393 Hz / 479 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.366 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## sim_pause

Registered sound, circuit bus. [sim_pause.wav](sim_pause.wav) · [sim_pause.png](sim_pause.png)

![sim_pause](sim_pause.png)

| Metric | Value |
| --- | --- |
| Length | 300.0 ms (13230 frames at 44100 Hz, mono) |
| Peak | -8.3 dBFS |
| RMS | -20.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.3 dB |
| Attack (10 to 90% of peak) | 3.06 ms |
| Decay to -20 dB | 216.9 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 753 per second |
| Dominant frequency (start / middle / end) | 471 Hz (A#4) / 373 Hz (F#4) / 296 Hz (D4) |
| Spectral centroid (start / middle / end) | 484 Hz / 378 Hz / 298 Hz |
| Spectral rolloff 85% (start / middle / end) | 490 Hz / 388 Hz / 307 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.366 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## sim_step

Registered sound, circuit bus. [sim_step.wav](sim_step.wav) · [sim_step.png](sim_step.png)

![sim_step](sim_step.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -6.7 dBFS |
| RMS | -19.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.8 dB |
| Attack (10 to 90% of peak) | 1.18 ms |
| Decay to -20 dB | 18.7 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0041 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1150 per second |
| Dominant frequency (start / middle / end) | 166 Hz (E3) / 156 Hz (D#3) / 147 Hz (D3) |
| Spectral centroid (start / middle / end) | 363 Hz / 156 Hz / 146 Hz |
| Spectral rolloff 85% (start / middle / end) | 215 Hz / 205 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.012 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 2.9% / 0.9% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## sim_reset

Registered sound, circuit bus. [sim_reset.wav](sim_reset.wav) · [sim_reset.png](sim_reset.png)

![sim_reset](sim_reset.png)

| Metric | Value |
| --- | --- |
| Length | 280.0 ms (12348 frames at 44100 Hz, mono) |
| Peak | -10.3 dBFS |
| RMS | -21.2 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 10.8 dB |
| Attack (10 to 90% of peak) | 1.61 ms |
| Decay to -20 dB | 205.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 714 per second |
| Dominant frequency (start / middle / end) | 534 Hz (C5) / 336 Hz (E4) / 213 Hz (G#3) |
| Spectral centroid (start / middle / end) | 535 Hz / 338 Hz / 213 Hz |
| Spectral rolloff 85% (start / middle / end) | 571 Hz / 361 Hz / 226 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.341 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## input_on

Registered sound, circuit bus. [input_on.wav](input_on.wav) · [input_on.png](input_on.png)

![input_on](input_on.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -9.0 dBFS |
| RMS | -21.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.7 dB |
| Attack (10 to 90% of peak) | 0.86 ms |
| Decay to -20 dB | 24.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1080 per second |
| Dominant frequency (start / middle / end) | 233 Hz (A#3) / 221 Hz (A3) / 208 Hz (G#3) |
| Spectral centroid (start / middle / end) | 346 Hz / 221 Hz / 209 Hz |
| Spectral rolloff 85% (start / middle / end) | 280 Hz / 258 Hz / 248 Hz |
| Spectral flatness (start / middle / end) | 0.006 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 2.2% / 0.1% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## input_off

Registered sound, circuit bus. [input_off.wav](input_off.wav) · [input_off.png](input_off.png)

![input_off](input_off.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -7.4 dBFS |
| RMS | -20.0 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.5 dB |
| Attack (10 to 90% of peak) | 1.11 ms |
| Decay to -20 dB | 25.1 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0022 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 880 per second |
| Dominant frequency (start / middle / end) | 184 Hz (F#3) / 170 Hz (F3) / 157 Hz (D#3) |
| Spectral centroid (start / middle / end) | 311 Hz / 170 Hz / 158 Hz |
| Spectral rolloff 85% (start / middle / end) | 226 Hz / 205 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 1.9% / 0.4% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## part_place

Registered sound, circuit bus. [part_place.wav](part_place.wav) · [part_place.png](part_place.png)

![part_place](part_place.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -5.8 dBFS |
| RMS | -22.1 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 16.2 dB |
| Attack (10 to 90% of peak) | 3.13 ms |
| Decay to -20 dB | 25.6 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1000 per second |
| Dominant frequency (start / middle / end) | 502 Hz (B4) / 464 Hz (A#4) / 430 Hz (A4) |
| Spectral centroid (start / middle / end) | 582 Hz / 483 Hz / 446 Hz |
| Spectral rolloff 85% (start / middle / end) | 549 Hz / 495 Hz / 463 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## part_pickup

Registered sound, circuit bus. [part_pickup.wav](part_pickup.wav) · [part_pickup.png](part_pickup.png)

![part_pickup](part_pickup.png)

| Metric | Value |
| --- | --- |
| Length | 60.0 ms (2646 frames at 44100 Hz, mono) |
| Peak | -11.7 dBFS |
| RMS | -23.9 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.2 dB |
| Attack (10 to 90% of peak) | 2.18 ms |
| Decay to -20 dB | 39.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 967 per second |
| Dominant frequency (start / middle / end) | 277 Hz (C#4) / 313 Hz (D#4) / 354 Hz (F4) |
| Spectral centroid (start / middle / end) | 675 Hz / 407 Hz / 382 Hz |
| Spectral rolloff 85% (start / middle / end) | 323 Hz / 345 Hz / 388 Hz |
| Spectral flatness (start / middle / end) | 0.029 / 0.008 / 0.002 |
| Energy above 12 kHz / below 60 Hz | 0.7% / 0.4% |
| Picture | 960 x 532 px, 0.073 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## part_drop

Registered sound, circuit bus. [part_drop.wav](part_drop.wav) · [part_drop.png](part_drop.png)

![part_drop](part_drop.png)

| Metric | Value |
| --- | --- |
| Length | 60.0 ms (2646 frames at 44100 Hz, mono) |
| Peak | -12.8 dBFS |
| RMS | -23.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 10.9 dB |
| Attack (10 to 90% of peak) | 1.88 ms |
| Decay to -20 dB | 46.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0004 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 900 per second |
| Dominant frequency (start / middle / end) | 303 Hz (D#4) / 253 Hz (B3) / 211 Hz (G#3) |
| Spectral centroid (start / middle / end) | 414 Hz / 284 Hz / 219 Hz |
| Spectral rolloff 85% (start / middle / end) | 345 Hz / 291 Hz / 248 Hz |
| Spectral flatness (start / middle / end) | 0.009 / 0.002 / 0.001 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.1% |
| Picture | 960 x 532 px, 0.073 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## part_delete

Registered sound, circuit bus. [part_delete.wav](part_delete.wav) · [part_delete.png](part_delete.png)

![part_delete](part_delete.png)

| Metric | Value |
| --- | --- |
| Length | 130.0 ms (5733 frames at 44100 Hz, mono) |
| Peak | -4.0 dBFS |
| RMS | -20.1 dBFS |
| Loudness (A-weighted RMS, active part) | -24.9 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -32.6 dBFS (bus gain -7.8 dB) |
| Crest factor | 16.1 dB |
| Attack (10 to 90% of peak) | 3.38 ms |
| Decay to -20 dB | 81.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0012 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 8231 per second |
| Dominant frequency (start / middle / end) | 178 Hz (F3) / 137 Hz (C#3) / 152 Hz (D#3) |
| Spectral centroid (start / middle / end) | 1443 Hz / 2333 Hz / 4022 Hz |
| Spectral rolloff 85% (start / middle / end) | 2444 Hz / 4382 Hz / 7946 Hz |
| Spectral flatness (start / middle / end) | 0.091 / 0.156 / 0.267 |
| Energy above 12 kHz / below 60 Hz | 2.9% / 1.2% |
| Picture | 960 x 532 px, 0.159 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## part_delete_many

Registered sound, circuit bus. [part_delete_many.wav](part_delete_many.wav) · [part_delete_many.png](part_delete_many.png)

![part_delete_many](part_delete_many.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -10.6 dBFS |
| RMS | -24.4 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 13.9 dB |
| Attack (10 to 90% of peak) | 2.09 ms |
| Decay to -20 dB | 32.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2120 per second |
| Dominant frequency (start / middle / end) | 299 Hz (D4) / 240 Hz (B3) / 193 Hz (G3) |
| Spectral centroid (start / middle / end) | 662 Hz / 596 Hz / 440 Hz |
| Spectral rolloff 85% (start / middle / end) | 355 Hz / 291 Hz / 248 Hz |
| Spectral flatness (start / middle / end) | 0.027 / 0.026 / 0.018 |
| Energy above 12 kHz / below 60 Hz | 0.9% / 0.2% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## select

Registered sound, circuit bus. [select.wav](select.wav) · [select.png](select.png)

![select](select.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -18.7 dBFS |
| RMS | -30.9 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.2 dB |
| Attack (10 to 90% of peak) | 1.88 ms |
| Decay to -20 dB | 18.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2450 per second |
| Dominant frequency (start / middle / end) | 1277 Hz (D#6) / 1229 Hz (D#6) / 1184 Hz (D6) |
| Spectral centroid (start / middle / end) | 1278 Hz / 1231 Hz / 1185 Hz |
| Spectral rolloff 85% (start / middle / end) | 1324 Hz / 1281 Hz / 1238 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## box_select

Registered sound, circuit bus. [box_select.wav](box_select.wav) · [box_select.png](box_select.png)

![box_select](box_select.png)

| Metric | Value |
| --- | --- |
| Length | 100.0 ms (4410 frames at 44100 Hz, mono) |
| Peak | -12.2 dBFS |
| RMS | -21.8 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 9.6 dB |
| Attack (10 to 90% of peak) | 2.06 ms |
| Decay to -20 dB | 93.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1460 per second |
| Dominant frequency (start / middle / end) | 559 Hz (C#5) / 702 Hz (F5) / 883 Hz (A5) |
| Spectral centroid (start / middle / end) | 557 Hz / 788 Hz / 889 Hz |
| Spectral rolloff 85% (start / middle / end) | 581 Hz / 1001 Hz / 926 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.122 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## copy

Registered sound, circuit bus. [copy.wav](copy.wav) · [copy.png](copy.png)

![copy](copy.png)

| Metric | Value |
| --- | --- |
| Length | 110.0 ms (4851 frames at 44100 Hz, mono) |
| Peak | -12.5 dBFS |
| RMS | -23.5 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 11.0 dB |
| Attack (10 to 90% of peak) | 1.56 ms |
| Decay to -20 dB | 36.2 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1782 per second |
| Dominant frequency (start / middle / end) | 700 Hz (F5) / 1050 Hz (C6) / 1050 Hz (C6) |
| Spectral centroid (start / middle / end) | 700 Hz / 1049 Hz / 1050 Hz |
| Spectral rolloff 85% (start / middle / end) | 721 Hz / 1077 Hz / 1066 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.134 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## paste

Registered sound, circuit bus. [paste.wav](paste.wav) · [paste.png](paste.png)

![paste](paste.png)

| Metric | Value |
| --- | --- |
| Length | 130.0 ms (5733 frames at 44100 Hz, mono) |
| Peak | -12.4 dBFS |
| RMS | -23.4 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 11.0 dB |
| Attack (10 to 90% of peak) | 1.88 ms |
| Decay to -20 dB | 100.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1677 per second |
| Dominant frequency (start / middle / end) | 1050 Hz (C6) / 700 Hz (F5) / 700 Hz (F5) |
| Spectral centroid (start / middle / end) | 1050 Hz / 700 Hz / 700 Hz |
| Spectral rolloff 85% (start / middle / end) | 1066 Hz / 721 Hz / 711 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.159 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## undo

Registered sound, circuit bus. [undo.wav](undo.wav) · [undo.png](undo.png)

![undo](undo.png)

| Metric | Value |
| --- | --- |
| Length | 100.0 ms (4410 frames at 44100 Hz, mono) |
| Peak | -13.0 dBFS |
| RMS | -23.3 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 10.3 dB |
| Attack (10 to 90% of peak) | 1.68 ms |
| Decay to -20 dB | 80.1 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1380 per second |
| Dominant frequency (start / middle / end) | 826 Hz (G#5) / 689 Hz (F5) / 574 Hz (D5) |
| Spectral centroid (start / middle / end) | 828 Hz / 690 Hz / 576 Hz |
| Spectral rolloff 85% (start / middle / end) | 851 Hz / 711 Hz / 603 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.122 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## redo

Registered sound, circuit bus. [redo.wav](redo.wav) · [redo.png](redo.png)

![redo](redo.png)

| Metric | Value |
| --- | --- |
| Length | 100.0 ms (4410 frames at 44100 Hz, mono) |
| Peak | -11.3 dBFS |
| RMS | -21.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -31.7 dBFS (bus gain -7.8 dB) |
| Crest factor | 10.3 dB |
| Attack (10 to 90% of peak) | 2.00 ms |
| Decay to -20 dB | 80.1 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1380 per second |
| Dominant frequency (start / middle / end) | 567 Hz (C#5) / 680 Hz (F5) / 816 Hz (G#5) |
| Spectral centroid (start / middle / end) | 566 Hz / 679 Hz / 814 Hz |
| Spectral rolloff 85% (start / middle / end) | 592 Hz / 700 Hz / 840 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.122 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## undo_empty

Registered sound, circuit bus. [undo_empty.wav](undo_empty.wav) · [undo_empty.png](undo_empty.png)

![undo_empty](undo_empty.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -6.6 dBFS |
| RMS | -17.2 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -37.8 dBFS (bus gain -7.8 dB) |
| Crest factor | 10.6 dB |
| Attack (10 to 90% of peak) | 4.72 ms |
| Decay to -20 dB | 45.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0040 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 286 per second |
| Dominant frequency (start / middle / end) | 143 Hz (D3) / 129 Hz (C3) / 116 Hz (A#2) |
| Spectral centroid (start / middle / end) | 162 Hz / 136 Hz / 117 Hz |
| Spectral rolloff 85% (start / middle / end) | 183 Hz / 161 Hz / 140 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.8% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## button_click

Registered sound, interface bus. [button_click.wav](button_click.wav) · [button_click.png](button_click.png)

![button_click](button_click.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -6.3 dBFS |
| RMS | -20.6 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -33.8 dBFS (bus gain -3.9 dB) |
| Crest factor | 14.3 dB |
| Attack (10 to 90% of peak) | 0.79 ms |
| Decay to -20 dB | 22.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0045 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 520 per second |
| Dominant frequency (start / middle / end) | 192 Hz (G3) / 175 Hz (F3) / 159 Hz (D#3) |
| Spectral centroid (start / middle / end) | 283 Hz / 176 Hz / 160 Hz |
| Spectral rolloff 85% (start / middle / end) | 237 Hz / 215 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.5% / 1.5% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## button_hover

Registered sound, interface bus. [button_hover.wav](button_hover.wav) · [button_hover.png](button_hover.png)

![button_hover](button_hover.png)

| Metric | Value |
| --- | --- |
| Length | 45.0 ms (1985 frames at 44100 Hz, mono) |
| Peak | -23.3 dBFS |
| RMS | -33.7 dBFS |
| Loudness (A-weighted RMS, active part) | -32.5 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -36.4 dBFS (bus gain -3.9 dB) |
| Crest factor | 10.4 dB |
| Attack (10 to 90% of peak) | 4.76 ms |
| Decay to -20 dB | 27.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3599 per second |
| Dominant frequency (start / middle / end) | 1800 Hz (A6) / 1800 Hz (A6) / 1800 Hz (A6) |
| Spectral centroid (start / middle / end) | 1800 Hz / 1800 Hz / 1800 Hz |
| Spectral rolloff 85% (start / middle / end) | 1852 Hz / 1841 Hz / 1841 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.055 ms per pixel, amplitude scale +-0.1 |
| File | file in sync with the spec |

No warnings.

## panel_open

Registered sound, interface bus. [panel_open.wav](panel_open.wav) · [panel_open.png](panel_open.png)

![panel_open](panel_open.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -9.0 dBFS |
| RMS | -21.5 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -27.8 dBFS (bus gain -3.9 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 29.48 ms |
| Decay to -20 dB | 118.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0020 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 6160 per second |
| Dominant frequency (start / middle / end) | 394 Hz (G4) / 495 Hz (B4) / 603 Hz (D5) |
| Spectral centroid (start / middle / end) | 689 Hz / 2453 Hz / 2608 Hz |
| Spectral rolloff 85% (start / middle / end) | 420 Hz / 4188 Hz / 4780 Hz |
| Spectral flatness (start / middle / end) | 0.022 / 0.150 / 0.158 |
| Energy above 12 kHz / below 60 Hz | 2.3% / 1.3% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## panel_close

Registered sound, interface bus. [panel_close.wav](panel_close.wav) · [panel_close.png](panel_close.png)

![panel_close](panel_close.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -9.0 dBFS |
| RMS | -22.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -27.9 dBFS (bus gain -3.9 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 39.98 ms |
| Decay to -20 dB | 130.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0032 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 7140 per second |
| Dominant frequency (start / middle / end) | 632 Hz (D#5) / 456 Hz (A#4) / 249 Hz (B3) |
| Spectral centroid (start / middle / end) | 1782 Hz / 2430 Hz / 2696 Hz |
| Spectral rolloff 85% (start / middle / end) | 2627 Hz / 4296 Hz / 5006 Hz |
| Spectral flatness (start / middle / end) | 0.092 / 0.152 / 0.165 |
| Energy above 12 kHz / below 60 Hz | 2.8% / 1.9% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## save_ok

Registered sound, interface bus. [save_ok.wav](save_ok.wav) · [save_ok.png](save_ok.png)

![save_ok](save_ok.png)

| Metric | Value |
| --- | --- |
| Length | 340.0 ms (14994 frames at 44100 Hz, mono) |
| Peak | -8.5 dBFS |
| RMS | -20.2 dBFS |
| Loudness (A-weighted RMS, active part) | -23.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -27.4 dBFS (bus gain -3.9 dB) |
| Crest factor | 11.7 dB |
| Attack (10 to 90% of peak) | 5.62 ms |
| Decay to -20 dB | 251.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1053 per second |
| Dominant frequency (start / middle / end) | 440 Hz (A4) / 554 Hz (C#5) / 554 Hz (C#5) |
| Spectral centroid (start / middle / end) | 461 Hz / 558 Hz / 564 Hz |
| Spectral rolloff 85% (start / middle / end) | 447 Hz / 560 Hz / 560 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.415 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## toast_error

Registered sound, interface bus. [toast_error.wav](toast_error.wav) · [toast_error.png](toast_error.png)

![toast_error](toast_error.png)

| Metric | Value |
| --- | --- |
| Length | 400.0 ms (17640 frames at 44100 Hz, mono) |
| Peak | -5.4 dBFS |
| RMS | -17.8 dBFS |
| Loudness (A-weighted RMS, active part) | -21.9 dBFS |
| Class target | error: -22 dB +-3, at most 450 ms |
| Loudness in context (default bus volume) | -25.8 dBFS (bus gain -3.9 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 3.56 ms |
| Decay to -20 dB | 223.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 785 per second |
| Dominant frequency (start / middle / end) | 425 Hz (G#4) / 393 Hz (G4) / 364 Hz (F#4) |
| Spectral centroid (start / middle / end) | 431 Hz / 394 Hz / 365 Hz |
| Spectral rolloff 85% (start / middle / end) | 431 Hz / 398 Hz / 371 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.488 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## toast_warning

Registered sound, interface bus. [toast_warning.wav](toast_warning.wav) · [toast_warning.png](toast_warning.png)

![toast_warning](toast_warning.png)

| Metric | Value |
| --- | --- |
| Length | 210.0 ms (9261 frames at 44100 Hz, mono) |
| Peak | -5.7 dBFS |
| RMS | -20.2 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -27.9 dBFS (bus gain -3.9 dB) |
| Crest factor | 14.4 dB |
| Attack (10 to 90% of peak) | 1.47 ms |
| Decay to -20 dB | 167.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0007 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 981 per second |
| Dominant frequency (start / middle / end) | 434 Hz (A4) / 445 Hz (A4) / 428 Hz (A4) |
| Spectral centroid (start / middle / end) | 442 Hz / 687 Hz / 428 Hz |
| Spectral rolloff 85% (start / middle / end) | 441 Hz / 495 Hz / 441 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.017 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.1% |
| Picture | 960 x 532 px, 0.256 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## title_appear

Registered sound, interface bus. [title_appear.wav](title_appear.wav) · [title_appear.png](title_appear.png)

![title_appear](title_appear.png)

| Metric | Value |
| --- | --- |
| Length | 1450.0 ms (63945 frames at 44100 Hz, mono) |
| Peak | -2.0 dBFS |
| RMS | -13.2 dBFS |
| Loudness (A-weighted RMS, active part) | -20.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -23.9 dBFS (bus gain -3.9 dB) |
| Crest factor | 11.2 dB |
| Attack (10 to 90% of peak) | 206.96 ms |
| Decay to -20 dB | 966.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 783 per second |
| Dominant frequency (start / middle / end) | 220 Hz (A3) / 440 Hz (A4) / 440 Hz (A4) |
| Spectral centroid (start / middle / end) | 257 Hz / 432 Hz / 403 Hz |
| Spectral rolloff 85% (start / middle / end) | 330 Hz / 554 Hz / 554 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.768 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## menu_hover

Registered sound, interface bus. [menu_hover.wav](menu_hover.wav) · [menu_hover.png](menu_hover.png)

![menu_hover](menu_hover.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -22.6 dBFS |
| RMS | -33.5 dBFS |
| Loudness (A-weighted RMS, active part) | -32.5 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -36.3 dBFS (bus gain -3.9 dB) |
| Crest factor | 10.8 dB |
| Attack (10 to 90% of peak) | 4.72 ms |
| Decay to -20 dB | 27.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3000 per second |
| Dominant frequency (start / middle / end) | 1500 Hz (F#6) / 1500 Hz (F#6) / 1500 Hz (F#6) |
| Spectral centroid (start / middle / end) | 1500 Hz / 1500 Hz / 1500 Hz |
| Spectral rolloff 85% (start / middle / end) | 1540 Hz / 1540 Hz / 1540 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.1 |
| File | file in sync with the spec |

No warnings.

## menu_click

Registered sound, interface bus. [menu_click.wav](menu_click.wav) · [menu_click.png](menu_click.png)

![menu_click](menu_click.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -10.7 dBFS |
| RMS | -24.2 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -33.9 dBFS (bus gain -3.9 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 0.59 ms |
| Decay to -20 dB | 30.7 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0008 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 714 per second |
| Dominant frequency (start / middle / end) | 318 Hz (D#4) / 295 Hz (D4) / 274 Hz (C#4) |
| Spectral centroid (start / middle / end) | 366 Hz / 302 Hz / 280 Hz |
| Spectral rolloff 85% (start / middle / end) | 345 Hz / 323 Hz / 301 Hz |
| Spectral flatness (start / middle / end) | 0.003 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.4% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## menu_back

Registered sound, interface bus. [menu_back.wav](menu_back.wav) · [menu_back.png](menu_back.png)

![menu_back](menu_back.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -8.0 dBFS |
| RMS | -22.4 dBFS |
| Loudness (A-weighted RMS, active part) | -29.9 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -33.8 dBFS (bus gain -3.9 dB) |
| Crest factor | 14.4 dB |
| Attack (10 to 90% of peak) | 0.70 ms |
| Decay to -20 dB | 31.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0030 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 714 per second |
| Dominant frequency (start / middle / end) | 249 Hz (B3) / 225 Hz (A3) / 204 Hz (G#3) |
| Spectral centroid (start / middle / end) | 286 Hz / 231 Hz / 209 Hz |
| Spectral rolloff 85% (start / middle / end) | 280 Hz / 258 Hz / 237 Hz |
| Spectral flatness (start / middle / end) | 0.002 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 1.1% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## start_transition

Registered sound, interface bus. [start_transition.wav](start_transition.wav) · [start_transition.png](start_transition.png)

![start_transition](start_transition.png)

| Metric | Value |
| --- | --- |
| Length | 800.0 ms (35280 frames at 44100 Hz, mono) |
| Peak | -8.0 dBFS |
| RMS | -16.0 dBFS |
| Loudness (A-weighted RMS, active part) | -20.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -23.8 dBFS (bus gain -3.9 dB) |
| Crest factor | 8.0 dB |
| Attack (10 to 90% of peak) | 468.91 ms |
| Decay to -20 dB | 179.4 ms |
| Decay to -60 dB | 199.4 ms |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 820 per second |
| Dominant frequency (start / middle / end) | 243 Hz (B3) / 352 Hz (F4) / 577 Hz (D5) |
| Spectral centroid (start / middle / end) | 249 Hz / 359 Hz / 596 Hz |
| Spectral rolloff 85% (start / middle / end) | 253 Hz / 382 Hz / 646 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.976 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## slider_tick

Registered sound, interface bus. [slider_tick.wav](slider_tick.wav) · [slider_tick.png](slider_tick.png)

![slider_tick](slider_tick.png)

| Metric | Value |
| --- | --- |
| Length | 20.0 ms (882 frames at 44100 Hz, mono) |
| Peak | -13.8 dBFS |
| RMS | -31.5 dBFS |
| Loudness (A-weighted RMS, active part) | -31.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -34.9 dBFS (bus gain -3.9 dB) |
| Crest factor | 17.7 dB |
| Attack (10 to 90% of peak) | 1.09 ms |
| Decay to -20 dB | 4.8 ms |
| Decay to -60 dB | 15.6 ms |
| DC offset | -0.0049 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 13400 per second |
| Dominant frequency (start / middle / end) | 16 Hz (C0) / 2314 Hz (D7) / 3648 Hz (A#7) |
| Spectral centroid (start / middle / end) | 3462 Hz / 6873 Hz / 4401 Hz |
| Spectral rolloff 85% (start / middle / end) | 7160 Hz / 14503 Hz / 7171 Hz |
| Spectral flatness (start / middle / end) | 0.272 / 0.522 / 0.229 |
| Energy above 12 kHz / below 60 Hz | 9.0% / 8.4% |
| Picture | 960 x 532 px, 0.024 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## toggle_on

Registered sound, interface bus. [toggle_on.wav](toggle_on.wav) · [toggle_on.png](toggle_on.png)

![toggle_on](toggle_on.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -9.5 dBFS |
| RMS | -24.3 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -33.9 dBFS (bus gain -3.9 dB) |
| Crest factor | 14.8 dB |
| Attack (10 to 90% of peak) | 0.77 ms |
| Decay to -20 dB | 24.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0012 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1040 per second |
| Dominant frequency (start / middle / end) | 316 Hz (D#4) / 351 Hz (F4) / 390 Hz (G4) |
| Spectral centroid (start / middle / end) | 412 Hz / 360 Hz / 397 Hz |
| Spectral rolloff 85% (start / middle / end) | 355 Hz / 388 Hz / 431 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.4% / 0.3% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## toggle_off

Registered sound, interface bus. [toggle_off.wav](toggle_off.wav) · [toggle_off.png](toggle_off.png)

![toggle_off](toggle_off.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -11.2 dBFS |
| RMS | -26.0 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -33.9 dBFS (bus gain -3.9 dB) |
| Crest factor | 14.7 dB |
| Attack (10 to 90% of peak) | 1.52 ms |
| Decay to -20 dB | 23.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0006 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 800 per second |
| Dominant frequency (start / middle / end) | 400 Hz (G4) / 360 Hz (F#4) / 324 Hz (E4) |
| Spectral centroid (start / middle / end) | 494 Hz / 370 Hz / 332 Hz |
| Spectral rolloff 85% (start / middle / end) | 441 Hz / 398 Hz / 366 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.4% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## clock_tick

Registered sound, circuit bus. [clock_tick.wav](clock_tick.wav) · [clock_tick.png](clock_tick.png)

![clock_tick](clock_tick.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -14.3 dBFS |
| RMS | -30.1 dBFS |
| Loudness (A-weighted RMS, active part) | -33.2 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -40.9 dBFS (bus gain -7.8 dB) |
| Crest factor | 15.8 dB |
| Attack (10 to 90% of peak) | 0.48 ms |
| Decay to -20 dB | 18.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1450 per second |
| Dominant frequency (start / middle / end) | 403 Hz (G4) / 361 Hz (F#4) / 325 Hz (E4) |
| Spectral centroid (start / middle / end) | 1105 Hz / 382 Hz / 338 Hz |
| Spectral rolloff 85% (start / middle / end) | 495 Hz / 420 Hz / 377 Hz |
| Spectral flatness (start / middle / end) | 0.052 / 0.001 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 3.6% / 0.1% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## clock_tock

Registered sound, circuit bus. [clock_tock.wav](clock_tock.wav) · [clock_tock.png](clock_tock.png)

![clock_tock](clock_tock.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -15.4 dBFS |
| RMS | -29.5 dBFS |
| Loudness (A-weighted RMS, active part) | -34.5 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -42.3 dBFS (bus gain -7.8 dB) |
| Crest factor | 14.1 dB |
| Attack (10 to 90% of peak) | 0.59 ms |
| Decay to -20 dB | 21.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1100 per second |
| Dominant frequency (start / middle / end) | 325 Hz (E4) / 294 Hz (D4) / 266 Hz (C4) |
| Spectral centroid (start / middle / end) | 544 Hz / 306 Hz / 277 Hz |
| Spectral rolloff 85% (start / middle / end) | 388 Hz / 345 Hz / 323 Hz |
| Spectral flatness (start / middle / end) | 0.015 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 1.2% / 0.1% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## relay_chatter

Registered sound, circuit bus. [relay_chatter.wav](relay_chatter.wav) · [relay_chatter.png](relay_chatter.png)

![relay_chatter](relay_chatter.png)

| Metric | Value |
| --- | --- |
| Length | 14.0 ms (617 frames at 44100 Hz, mono) |
| Peak | -19.6 dBFS |
| RMS | -31.9 dBFS |
| Loudness (A-weighted RMS, active part) | -33.5 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -41.3 dBFS (bus gain -7.8 dB) |
| Crest factor | 12.3 dB |
| Attack (10 to 90% of peak) | 0.59 ms |
| Decay to -20 dB | 7.6 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0006 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2430 per second |
| Dominant frequency (start / middle / end) | 484 Hz (B4) / 448 Hz (A4) / 414 Hz (G#4) |
| Spectral centroid (start / middle / end) | 1424 Hz / 472 Hz / 426 Hz |
| Spectral rolloff 85% (start / middle / end) | 1561 Hz / 603 Hz / 571 Hz |
| Spectral flatness (start / middle / end) | 0.079 / 0.001 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 4.1% / 0.1% |
| Picture | 960 x 532 px, 0.017 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## check_pass

Registered sound, interface bus. [check_pass.wav](check_pass.wav) · [check_pass.png](check_pass.png)

![check_pass](check_pass.png)

| Metric | Value |
| --- | --- |
| Length | 920.0 ms (40572 frames at 44100 Hz, mono) |
| Peak | -5.8 dBFS |
| RMS | -19.4 dBFS |
| Loudness (A-weighted RMS, active part) | -20.8 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -24.7 dBFS (bus gain -3.9 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 230.29 ms |
| Decay to -20 dB | 353.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1474 per second |
| Dominant frequency (start / middle / end) | 659 Hz (E5) / 784 Hz (G5) / 784 Hz (G5) |
| Spectral centroid (start / middle / end) | 646 Hz / 752 Hz / 754 Hz |
| Spectral rolloff 85% (start / middle / end) | 662 Hz / 786 Hz / 786 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.122 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## check_fail

Registered sound, interface bus. [check_fail.wav](check_fail.wav) · [check_fail.png](check_fail.png)

![check_fail](check_fail.png)

| Metric | Value |
| --- | --- |
| Length | 570.0 ms (25137 frames at 44100 Hz, mono) |
| Peak | -4.9 dBFS |
| RMS | -17.4 dBFS |
| Loudness (A-weighted RMS, active part) | -22.6 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain -3.9 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 129.98 ms |
| Decay to -20 dB | 210.8 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 684 per second |
| Dominant frequency (start / middle / end) | 392 Hz (G4) / 330 Hz (E4) / 330 Hz (E4) |
| Spectral centroid (start / middle / end) | 379 Hz / 336 Hz / 332 Hz |
| Spectral rolloff 85% (start / middle / end) | 396 Hz / 334 Hz / 334 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.695 ms per pixel, amplitude scale +-1 |
| File | file in sync with the spec |

No warnings.

## title_ambience

Registered sound, ambient bus. [title_ambience.wav](title_ambience.wav) · [title_ambience.png](title_ambience.png)

![title_ambience](title_ambience.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -13.8 dBFS |
| RMS | -27.1 dBFS |
| Loudness (A-weighted RMS, active part) | -38.0 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -50.7 dBFS (bus gain -12.8 dB) |
| Crest factor | 13.2 dB |
| Attack (10 to 90% of peak) | 10073.06 ms |
| Decay to -20 dB | 9499.9 ms |
| Decay to -60 dB | 9674.2 ms |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 414 per second |
| Dominant frequency (start / middle / end) | 110 Hz (A2) / 110 Hz (A2) / 110 Hz (A2) |
| Spectral centroid (start / middle / end) | 166 Hz / 175 Hz / 179 Hz |
| Spectral rolloff 85% (start / middle / end) | 255 Hz / 273 Hz / 282 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 4.5% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.5 |
| File | file in sync with the spec |

No warnings.

## editor_room_tone

Registered sound, ambient bus. [editor_room_tone.wav](editor_room_tone.wav) · [editor_room_tone.png](editor_room_tone.png)

![editor_room_tone](editor_room_tone.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -14.3 dBFS |
| RMS | -27.2 dBFS |
| Loudness (A-weighted RMS, active part) | -38.0 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -50.7 dBFS (bus gain -12.8 dB) |
| Crest factor | 12.9 dB |
| Attack (10 to 90% of peak) | 850.68 ms |
| Decay to -20 dB | 8592.2 ms |
| Decay to -60 dB | 8770.5 ms |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 429 per second |
| Dominant frequency (start / middle / end) | 124 Hz (B2) / 137 Hz (C#3) / 84 Hz (E2) |
| Spectral centroid (start / middle / end) | 180 Hz / 175 Hz / 176 Hz |
| Spectral rolloff 85% (start / middle / end) | 277 Hz / 268 Hz / 263 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 5.6% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.2 |
| File | file in sync with the spec |

No warnings.

## ui_click.soft

Candidate. [ui_click.soft.wav](ui_click.soft.wav) · [ui_click.soft.png](ui_click.soft.png)

![ui_click.soft](ui_click.soft.png)

| Metric | Value |
| --- | --- |
| Length | 45.0 ms (1985 frames at 44100 Hz, mono) |
| Peak | -17.1 dBFS |
| RMS | -28.9 dBFS |
| Loudness (A-weighted RMS, active part) | -29.2 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -29.2 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.9 dB |
| Attack (10 to 90% of peak) | 0.73 ms |
| Decay to -20 dB | 23.1 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1466 per second |
| Dominant frequency (start / middle / end) | 848 Hz (G#5) / 746 Hz (F#5) / 656 Hz (E5) |
| Spectral centroid (start / middle / end) | 850 Hz / 748 Hz / 658 Hz |
| Spectral rolloff 85% (start / middle / end) | 894 Hz / 797 Hz / 700 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.055 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## ui_click.bright

Candidate. [ui_click.bright.wav](ui_click.bright.wav) · [ui_click.bright.png](ui_click.bright.png)

![ui_click.bright](ui_click.bright.png)

| Metric | Value |
| --- | --- |
| Length | 45.0 ms (1985 frames at 44100 Hz, mono) |
| Peak | -17.7 dBFS |
| RMS | -32.8 dBFS |
| Loudness (A-weighted RMS, active part) | -29.6 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -29.6 dBFS (bus gain 0.0 dB) |
| Crest factor | 15.1 dB |
| Attack (10 to 90% of peak) | 0.84 ms |
| Decay to -20 dB | 13.7 ms |
| Decay to -60 dB | 40.9 ms |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3999 per second |
| Dominant frequency (start / middle / end) | 2319 Hz (D7) / 2155 Hz (C#7) / 2002 Hz (B6) |
| Spectral centroid (start / middle / end) | 2376 Hz / 2209 Hz / 2052 Hz |
| Spectral rolloff 85% (start / middle / end) | 2390 Hz / 2229 Hz / 2078 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.055 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## wire_start.chirp

Candidate. [wire_start.chirp.wav](wire_start.chirp.wav) · [wire_start.chirp.png](wire_start.chirp.png)

![wire_start.chirp](wire_start.chirp.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -16.8 dBFS |
| RMS | -27.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.7 dB |
| Attack (10 to 90% of peak) | 2.00 ms |
| Decay to -20 dB | 50.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1257 per second |
| Dominant frequency (start / middle / end) | 552 Hz (C#5) / 626 Hz (D#5) / 709 Hz (F5) |
| Spectral centroid (start / middle / end) | 551 Hz / 624 Hz / 708 Hz |
| Spectral rolloff 85% (start / middle / end) | 581 Hz / 657 Hz / 732 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## wire_start.tick

Candidate. [wire_start.tick.wav](wire_start.tick.wav) · [wire_start.tick.png](wire_start.tick.png)

![wire_start.tick](wire_start.tick.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -9.5 dBFS |
| RMS | -22.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.2 dB |
| Attack (10 to 90% of peak) | 2.65 ms |
| Decay to -20 dB | 23.0 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 680 per second |
| Dominant frequency (start / middle / end) | 249 Hz (B3) / 230 Hz (A#3) / 212 Hz (G#3) |
| Spectral centroid (start / middle / end) | 384 Hz / 240 Hz / 213 Hz |
| Spectral rolloff 85% (start / middle / end) | 291 Hz / 269 Hz / 248 Hz |
| Spectral flatness (start / middle / end) | 0.010 / 0.001 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.5% / 0.1% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## wire_start.pluck

Candidate. [wire_start.pluck.wav](wire_start.pluck.wav) · [wire_start.pluck.png](wire_start.pluck.png)

![wire_start.pluck](wire_start.pluck.png)

| Metric | Value |
| --- | --- |
| Length | 60.0 ms (2646 frames at 44100 Hz, mono) |
| Peak | -14.2 dBFS |
| RMS | -26.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.3 dB |
| Attack (10 to 90% of peak) | 1.45 ms |
| Decay to -20 dB | 36.4 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 867 per second |
| Dominant frequency (start / middle / end) | 440 Hz (A4) / 440 Hz (A4) / 440 Hz (A4) |
| Spectral centroid (start / middle / end) | 488 Hz / 464 Hz / 458 Hz |
| Spectral rolloff 85% (start / middle / end) | 484 Hz / 474 Hz / 474 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.073 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## wire_snap.pair

Candidate. [wire_snap.pair.wav](wire_snap.pair.wav) · [wire_snap.pair.png](wire_snap.pair.png)

![wire_snap.pair](wire_snap.pair.png)

| Metric | Value |
| --- | --- |
| Length | 185.0 ms (8159 frames at 44100 Hz, mono) |
| Peak | -12.3 dBFS |
| RMS | -24.0 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.7 dB |
| Attack (10 to 90% of peak) | 47.51 ms |
| Decay to -20 dB | 75.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2151 per second |
| Dominant frequency (start / middle / end) | 784 Hz (G5) / 1175 Hz (D6) / 1175 Hz (D6) |
| Spectral centroid (start / middle / end) | 857 Hz / 1171 Hz / 1175 Hz |
| Spectral rolloff 85% (start / middle / end) | 1141 Hz / 1184 Hz / 1184 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.226 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## wire_snap.click

Candidate. [wire_snap.click.wav](wire_snap.click.wav) · [wire_snap.click.png](wire_snap.click.png)

![wire_snap.click](wire_snap.click.png)

| Metric | Value |
| --- | --- |
| Length | 90.0 ms (3969 frames at 44100 Hz, mono) |
| Peak | -8.2 dBFS |
| RMS | -22.6 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.4 dB |
| Attack (10 to 90% of peak) | 2.09 ms |
| Decay to -20 dB | 45.6 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1556 per second |
| Dominant frequency (start / middle / end) | 306 Hz (D#4) / 279 Hz (C#4) / 255 Hz (C4) |
| Spectral centroid (start / middle / end) | 563 Hz / 504 Hz / 485 Hz |
| Spectral rolloff 85% (start / middle / end) | 1098 Hz / 1098 Hz / 1098 Hz |
| Spectral flatness (start / middle / end) | 0.003 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 2.0% / 0.0% |
| Picture | 960 x 532 px, 0.110 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## wire_snap.latch

Candidate. [wire_snap.latch.wav](wire_snap.latch.wav) · [wire_snap.latch.png](wire_snap.latch.png)

![wire_snap.latch](wire_snap.latch.png)

| Metric | Value |
| --- | --- |
| Length | 180.0 ms (7938 frames at 44100 Hz, mono) |
| Peak | -6.9 dBFS |
| RMS | -22.9 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 16.0 dB |
| Attack (10 to 90% of peak) | 1.61 ms |
| Decay to -20 dB | 86.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1311 per second |
| Dominant frequency (start / middle / end) | 523 Hz (C5) / 523 Hz (C5) / 523 Hz (C5) |
| Spectral centroid (start / middle / end) | 591 Hz / 523 Hz / 523 Hz |
| Spectral rolloff 85% (start / middle / end) | 549 Hz / 538 Hz / 538 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.0% |
| Picture | 960 x 532 px, 0.220 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## wire_cancel.fall

Candidate. [wire_cancel.fall.wav](wire_cancel.fall.wav) · [wire_cancel.fall.png](wire_cancel.fall.png)

![wire_cancel.fall](wire_cancel.fall.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -17.5 dBFS |
| RMS | -27.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.2 dB |
| Attack (10 to 90% of peak) | 1.66 ms |
| Decay to -20 dB | 57.2 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1029 per second |
| Dominant frequency (start / middle / end) | 594 Hz (D5) / 509 Hz (C5) / 436 Hz (A4) |
| Spectral centroid (start / middle / end) | 596 Hz / 510 Hz / 437 Hz |
| Spectral rolloff 85% (start / middle / end) | 624 Hz / 538 Hz / 463 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## wire_cancel.puff

Candidate. [wire_cancel.puff.wav](wire_cancel.puff.wav) · [wire_cancel.puff.png](wire_cancel.puff.png)

![wire_cancel.puff](wire_cancel.puff.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -12.5 dBFS |
| RMS | -28.4 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 15.9 dB |
| Attack (10 to 90% of peak) | 0.54 ms |
| Decay to -20 dB | 29.8 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0044 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 7343 per second |
| Dominant frequency (start / middle / end) | 276 Hz (C#4) / 234 Hz (A#3) / 649 Hz (E5) |
| Spectral centroid (start / middle / end) | 2052 Hz / 1698 Hz / 1774 Hz |
| Spectral rolloff 85% (start / middle / end) | 3305 Hz / 2821 Hz / 2541 Hz |
| Spectral flatness (start / middle / end) | 0.117 / 0.094 / 0.092 |
| Energy above 12 kHz / below 60 Hz | 3.5% / 5.2% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## wire_cancel.slack

Candidate. [wire_cancel.slack.wav](wire_cancel.slack.wav) · [wire_cancel.slack.png](wire_cancel.slack.png)

![wire_cancel.slack](wire_cancel.slack.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -10.2 dBFS |
| RMS | -23.6 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.4 dB |
| Attack (10 to 90% of peak) | 1.90 ms |
| Decay to -20 dB | 43.4 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0006 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 543 per second |
| Dominant frequency (start / middle / end) | 310 Hz (D#4) / 271 Hz (C#4) / 237 Hz (A#3) |
| Spectral centroid (start / middle / end) | 326 Hz / 282 Hz / 247 Hz |
| Spectral rolloff 85% (start / middle / end) | 345 Hz / 301 Hz / 269 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.1% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## wire_refused.dull

Candidate. [wire_refused.dull.wav](wire_refused.dull.wav) · [wire_refused.dull.png](wire_refused.dull.png)

![wire_refused.dull](wire_refused.dull.png)

| Metric | Value |
| --- | --- |
| Length | 160.0 ms (7056 frames at 44100 Hz, mono) |
| Peak | -4.6 dBFS |
| RMS | -16.8 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.3 dB |
| Attack (10 to 90% of peak) | 3.65 ms |
| Decay to -20 dB | 106.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 375 per second |
| Dominant frequency (start / middle / end) | 194 Hz (G3) / 191 Hz (G3) / 187 Hz (F#3) |
| Spectral centroid (start / middle / end) | 218 Hz / 197 Hz / 187 Hz |
| Spectral rolloff 85% (start / middle / end) | 215 Hz / 205 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.1% |
| Picture | 960 x 532 px, 0.195 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## wire_refused.thud

Candidate. [wire_refused.thud.wav](wire_refused.thud.wav) · [wire_refused.thud.png](wire_refused.thud.png)

![wire_refused.thud](wire_refused.thud.png)

| Metric | Value |
| --- | --- |
| Length | 140.0 ms (6174 frames at 44100 Hz, mono) |
| Peak | -3.5 dBFS |
| RMS | -17.1 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 2.77 ms |
| Decay to -20 dB | 76.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 386 per second |
| Dominant frequency (start / middle / end) | 215 Hz (A3) / 187 Hz (F#3) / 163 Hz (E3) |
| Spectral centroid (start / middle / end) | 229 Hz / 195 Hz / 169 Hz |
| Spectral rolloff 85% (start / middle / end) | 226 Hz / 205 Hz / 172 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.171 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## wire_refused.bump

Candidate. [wire_refused.bump.wav](wire_refused.bump.wav) · [wire_refused.bump.png](wire_refused.bump.png)

![wire_refused.bump](wire_refused.bump.png)

| Metric | Value |
| --- | --- |
| Length | 210.0 ms (9261 frames at 44100 Hz, mono) |
| Peak | -4.5 dBFS |
| RMS | -17.3 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.8 dB |
| Attack (10 to 90% of peak) | 2.49 ms |
| Decay to -20 dB | 149.9 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0004 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 438 per second |
| Dominant frequency (start / middle / end) | 247 Hz (B3) / 208 Hz (G#3) / 208 Hz (G#3) |
| Spectral centroid (start / middle / end) | 256 Hz / 216 Hz / 216 Hz |
| Spectral rolloff 85% (start / middle / end) | 258 Hz / 215 Hz / 215 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.1% |
| Picture | 960 x 532 px, 0.256 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## wire_delete.sweep

Candidate. [wire_delete.sweep.wav](wire_delete.sweep.wav) · [wire_delete.sweep.png](wire_delete.sweep.png)

![wire_delete.sweep](wire_delete.sweep.png)

| Metric | Value |
| --- | --- |
| Length | 130.0 ms (5733 frames at 44100 Hz, mono) |
| Peak | -20.8 dBFS |
| RMS | -30.8 dBFS |
| Loudness (A-weighted RMS, active part) | -32.0 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -32.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.0 dB |
| Attack (10 to 90% of peak) | 1.68 ms |
| Decay to -20 dB | 114.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1092 per second |
| Dominant frequency (start / middle / end) | 759 Hz (F#5) / 527 Hz (C5) / 365 Hz (F#4) |
| Spectral centroid (start / middle / end) | 760 Hz / 528 Hz / 367 Hz |
| Spectral rolloff 85% (start / middle / end) | 807 Hz / 560 Hz / 388 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.159 ms per pixel, amplitude scale +-0.1 |
| File | candidate (no file) |

No warnings.

## wire_delete.swish

Candidate. [wire_delete.swish.wav](wire_delete.swish.wav) · [wire_delete.swish.png](wire_delete.swish.png)

![wire_delete.swish](wire_delete.swish.png)

| Metric | Value |
| --- | --- |
| Length | 140.0 ms (6174 frames at 44100 Hz, mono) |
| Peak | -11.7 dBFS |
| RMS | -28.1 dBFS |
| Loudness (A-weighted RMS, active part) | -32.0 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -32.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 16.4 dB |
| Attack (10 to 90% of peak) | 1.79 ms |
| Decay to -20 dB | 64.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0008 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 8086 per second |
| Dominant frequency (start / middle / end) | 150 Hz (D3) / 127 Hz (C3) / 112 Hz (A2) |
| Spectral centroid (start / middle / end) | 1581 Hz / 1717 Hz / 2850 Hz |
| Spectral rolloff 85% (start / middle / end) | 2982 Hz / 3521 Hz / 6342 Hz |
| Spectral flatness (start / middle / end) | 0.097 / 0.105 / 0.187 |
| Energy above 12 kHz / below 60 Hz | 3.6% / 0.8% |
| Picture | 960 x 532 px, 0.171 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## wire_delete.snip

Candidate. [wire_delete.snip.wav](wire_delete.snip.wav) · [wire_delete.snip.png](wire_delete.snip.png)

![wire_delete.snip](wire_delete.snip.png)

| Metric | Value |
| --- | --- |
| Length | 80.0 ms (3528 frames at 44100 Hz, mono) |
| Peak | -12.3 dBFS |
| RMS | -28.3 dBFS |
| Loudness (A-weighted RMS, active part) | -32.0 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -32.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 16.0 dB |
| Attack (10 to 90% of peak) | 1.56 ms |
| Decay to -20 dB | 47.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1300 per second |
| Dominant frequency (start / middle / end) | 621 Hz (D#5) / 140 Hz (C#3) / 128 Hz (C3) |
| Spectral centroid (start / middle / end) | 485 Hz / 311 Hz / 220 Hz |
| Spectral rolloff 85% (start / middle / end) | 646 Hz / 495 Hz / 377 Hz |
| Spectral flatness (start / middle / end) | 0.003 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 1.2% / 0.3% |
| Picture | 960 x 532 px, 0.098 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## sim_run.rise

Candidate. [sim_run.rise.wav](sim_run.rise.wav) · [sim_run.rise.png](sim_run.rise.png)

![sim_run.rise](sim_run.rise.png)

| Metric | Value |
| --- | --- |
| Length | 300.0 ms (13230 frames at 44100 Hz, mono) |
| Peak | -10.0 dBFS |
| RMS | -19.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 9.5 dB |
| Attack (10 to 90% of peak) | 162.20 ms |
| Decay to -20 dB | 91.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 753 per second |
| Dominant frequency (start / middle / end) | 300 Hz (D4) / 373 Hz (F#4) / 456 Hz (A#4) |
| Spectral centroid (start / middle / end) | 313 Hz / 388 Hz / 476 Hz |
| Spectral rolloff 85% (start / middle / end) | 318 Hz / 393 Hz / 479 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.366 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## sim_pause.settle

Candidate. [sim_pause.settle.wav](sim_pause.settle.wav) · [sim_pause.settle.png](sim_pause.settle.png)

![sim_pause.settle](sim_pause.settle.png)

| Metric | Value |
| --- | --- |
| Length | 300.0 ms (13230 frames at 44100 Hz, mono) |
| Peak | -8.3 dBFS |
| RMS | -20.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.3 dB |
| Attack (10 to 90% of peak) | 3.06 ms |
| Decay to -20 dB | 216.9 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 753 per second |
| Dominant frequency (start / middle / end) | 471 Hz (A#4) / 373 Hz (F#4) / 296 Hz (D4) |
| Spectral centroid (start / middle / end) | 484 Hz / 378 Hz / 298 Hz |
| Spectral rolloff 85% (start / middle / end) | 490 Hz / 388 Hz / 307 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.366 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## sim_run.relay

Candidate. [sim_run.relay.wav](sim_run.relay.wav) · [sim_run.relay.png](sim_run.relay.png)

![sim_run.relay](sim_run.relay.png)

| Metric | Value |
| --- | --- |
| Length | 280.0 ms (12348 frames at 44100 Hz, mono) |
| Peak | -4.6 dBFS |
| RMS | -17.9 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.3 dB |
| Attack (10 to 90% of peak) | 2.83 ms |
| Decay to -20 dB | 257.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 643 per second |
| Dominant frequency (start / middle / end) | 224 Hz (A3) / 225 Hz (A3) / 283 Hz (C#4) |
| Spectral centroid (start / middle / end) | 230 Hz / 233 Hz / 293 Hz |
| Spectral rolloff 85% (start / middle / end) | 237 Hz / 237 Hz / 291 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.5% / 0.0% |
| Picture | 960 x 532 px, 0.341 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## sim_pause.relay

Candidate. [sim_pause.relay.wav](sim_pause.relay.wav) · [sim_pause.relay.png](sim_pause.relay.png)

![sim_pause.relay](sim_pause.relay.png)

| Metric | Value |
| --- | --- |
| Length | 280.0 ms (12348 frames at 44100 Hz, mono) |
| Peak | -3.8 dBFS |
| RMS | -18.6 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.9 dB |
| Attack (10 to 90% of peak) | 3.11 ms |
| Decay to -20 dB | 184.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 571 per second |
| Dominant frequency (start / middle / end) | 310 Hz (D#4) / 246 Hz (B3) / 190 Hz (F#3) |
| Spectral centroid (start / middle / end) | 299 Hz / 255 Hz / 197 Hz |
| Spectral rolloff 85% (start / middle / end) | 323 Hz / 258 Hz / 199 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.6% / 0.0% |
| Picture | 960 x 532 px, 0.341 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## sim_run.chime

Candidate. [sim_run.chime.wav](sim_run.chime.wav) · [sim_run.chime.png](sim_run.chime.png)

![sim_run.chime](sim_run.chime.png)

| Metric | Value |
| --- | --- |
| Length | 300.0 ms (13230 frames at 44100 Hz, mono) |
| Peak | -8.9 dBFS |
| RMS | -21.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.7 dB |
| Attack (10 to 90% of peak) | 83.04 ms |
| Decay to -20 dB | 122.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1393 per second |
| Dominant frequency (start / middle / end) | 523 Hz (C5) / 784 Hz (G5) / 784 Hz (G5) |
| Spectral centroid (start / middle / end) | 500 Hz / 751 Hz / 775 Hz |
| Spectral rolloff 85% (start / middle / end) | 533 Hz / 791 Hz / 791 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.366 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## sim_pause.chime

Candidate. [sim_pause.chime.wav](sim_pause.chime.wav) · [sim_pause.chime.png](sim_pause.chime.png)

![sim_pause.chime](sim_pause.chime.png)

| Metric | Value |
| --- | --- |
| Length | 300.0 ms (13230 frames at 44100 Hz, mono) |
| Peak | -9.2 dBFS |
| RMS | -21.1 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.9 dB |
| Attack (10 to 90% of peak) | 42.02 ms |
| Decay to -20 dB | 122.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 927 per second |
| Dominant frequency (start / middle / end) | 523 Hz (C5) / 392 Hz (G4) / 392 Hz (G4) |
| Spectral centroid (start / middle / end) | 578 Hz / 410 Hz / 397 Hz |
| Spectral rolloff 85% (start / middle / end) | 781 Hz / 404 Hz / 398 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.366 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## sim_step.blip

Candidate. [sim_step.blip.wav](sim_step.blip.wav) · [sim_step.blip.png](sim_step.blip.png)

![sim_step.blip](sim_step.blip.png)

| Metric | Value |
| --- | --- |
| Length | 35.0 ms (1544 frames at 44100 Hz, mono) |
| Peak | -18.8 dBFS |
| RMS | -30.3 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.5 dB |
| Attack (10 to 90% of peak) | 1.54 ms |
| Decay to -20 dB | 18.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1999 per second |
| Dominant frequency (start / middle / end) | 1000 Hz (B5) / 1000 Hz (B5) / 1000 Hz (B5) |
| Spectral centroid (start / middle / end) | 1000 Hz / 1000 Hz / 1000 Hz |
| Spectral rolloff 85% (start / middle / end) | 1055 Hz / 1055 Hz / 1055 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.043 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## sim_step.tock

Candidate. [sim_step.tock.wav](sim_step.tock.wav) · [sim_step.tock.png](sim_step.tock.png)

![sim_step.tock](sim_step.tock.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -6.7 dBFS |
| RMS | -19.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.8 dB |
| Attack (10 to 90% of peak) | 1.18 ms |
| Decay to -20 dB | 18.7 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0041 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1150 per second |
| Dominant frequency (start / middle / end) | 166 Hz (E3) / 156 Hz (D#3) / 147 Hz (D3) |
| Spectral centroid (start / middle / end) | 363 Hz / 156 Hz / 146 Hz |
| Spectral rolloff 85% (start / middle / end) | 215 Hz / 205 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.012 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 2.9% / 0.9% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## sim_step.ratchet

Candidate. [sim_step.ratchet.wav](sim_step.ratchet.wav) · [sim_step.ratchet.png](sim_step.ratchet.png)

![sim_step.ratchet](sim_step.ratchet.png)

| Metric | Value |
| --- | --- |
| Length | 30.0 ms (1323 frames at 44100 Hz, mono) |
| Peak | -15.2 dBFS |
| RMS | -29.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.3 dB |
| Attack (10 to 90% of peak) | 1.47 ms |
| Decay to -20 dB | 11.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1667 per second |
| Dominant frequency (start / middle / end) | 698 Hz (F5) / 700 Hz (F5) / 700 Hz (F5) |
| Spectral centroid (start / middle / end) | 800 Hz / 726 Hz / 725 Hz |
| Spectral rolloff 85% (start / middle / end) | 786 Hz / 775 Hz / 775 Hz |
| Spectral flatness (start / middle / end) | 0.009 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.6% / 0.1% |
| Picture | 960 x 532 px, 0.037 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## sim_reset.drop

Candidate. [sim_reset.drop.wav](sim_reset.drop.wav) · [sim_reset.drop.png](sim_reset.drop.png)

![sim_reset.drop](sim_reset.drop.png)

| Metric | Value |
| --- | --- |
| Length | 280.0 ms (12348 frames at 44100 Hz, mono) |
| Peak | -10.3 dBFS |
| RMS | -21.2 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.8 dB |
| Attack (10 to 90% of peak) | 1.61 ms |
| Decay to -20 dB | 205.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 714 per second |
| Dominant frequency (start / middle / end) | 534 Hz (C5) / 336 Hz (E4) / 213 Hz (G#3) |
| Spectral centroid (start / middle / end) | 535 Hz / 338 Hz / 213 Hz |
| Spectral rolloff 85% (start / middle / end) | 571 Hz / 361 Hz / 226 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.341 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## sim_reset.thunk

Candidate. [sim_reset.thunk.wav](sim_reset.thunk.wav) · [sim_reset.thunk.png](sim_reset.thunk.png)

![sim_reset.thunk](sim_reset.thunk.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -5.4 dBFS |
| RMS | -18.5 dBFS |
| Loudness (A-weighted RMS, active part) | -26.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -26.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.1 dB |
| Attack (10 to 90% of peak) | 2.38 ms |
| Decay to -20 dB | 142.7 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0004 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 670 per second |
| Dominant frequency (start / middle / end) | 239 Hz (A#3) / 330 Hz (E4) / 330 Hz (E4) |
| Spectral centroid (start / middle / end) | 269 Hz / 312 Hz / 265 Hz |
| Spectral rolloff 85% (start / middle / end) | 248 Hz / 345 Hz / 334 Hz |
| Spectral flatness (start / middle / end) | 0.002 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 0.2% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## sim_reset.twin

Candidate. [sim_reset.twin.wav](sim_reset.twin.wav) · [sim_reset.twin.png](sim_reset.twin.png)

![sim_reset.twin](sim_reset.twin.png)

| Metric | Value |
| --- | --- |
| Length | 300.0 ms (13230 frames at 44100 Hz, mono) |
| Peak | -8.5 dBFS |
| RMS | -19.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.1 dB |
| Attack (10 to 90% of peak) | 2.04 ms |
| Decay to -20 dB | 134.8 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 793 per second |
| Dominant frequency (start / middle / end) | 523 Hz (C5) / 349 Hz (F4) / 349 Hz (F4) |
| Spectral centroid (start / middle / end) | 511 Hz / 350 Hz / 349 Hz |
| Spectral rolloff 85% (start / middle / end) | 528 Hz / 355 Hz / 355 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.366 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## input_on.blip

Candidate. [input_on.blip.wav](input_on.blip.wav) · [input_on.blip.png](input_on.blip.png)

![input_on.blip](input_on.blip.png)

| Metric | Value |
| --- | --- |
| Length | 72.0 ms (3175 frames at 44100 Hz, mono) |
| Peak | -17.9 dBFS |
| RMS | -29.4 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.5 dB |
| Attack (10 to 90% of peak) | 2.04 ms |
| Decay to -20 dB | 50.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1972 per second |
| Dominant frequency (start / middle / end) | 740 Hz (F#5) / 1109 Hz (C#6) / 1109 Hz (C#6) |
| Spectral centroid (start / middle / end) | 740 Hz / 1091 Hz / 1102 Hz |
| Spectral rolloff 85% (start / middle / end) | 764 Hz / 1130 Hz / 1130 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.088 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## input_off.blip

Candidate. [input_off.blip.wav](input_off.blip.wav) · [input_off.blip.png](input_off.blip.png)

![input_off.blip](input_off.blip.png)

| Metric | Value |
| --- | --- |
| Length | 72.0 ms (3175 frames at 44100 Hz, mono) |
| Peak | -15.8 dBFS |
| RMS | -27.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.7 dB |
| Attack (10 to 90% of peak) | 1.68 ms |
| Decay to -20 dB | 50.7 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 972 per second |
| Dominant frequency (start / middle / end) | 622 Hz (D#5) / 415 Hz (G#4) / 415 Hz (G#4) |
| Spectral centroid (start / middle / end) | 622 Hz / 425 Hz / 420 Hz |
| Spectral rolloff 85% (start / middle / end) | 646 Hz / 441 Hz / 441 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.088 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## input_on.click

Candidate. [input_on.click.wav](input_on.click.wav) · [input_on.click.png](input_on.click.png)

![input_on.click](input_on.click.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -9.0 dBFS |
| RMS | -21.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.7 dB |
| Attack (10 to 90% of peak) | 0.86 ms |
| Decay to -20 dB | 24.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1080 per second |
| Dominant frequency (start / middle / end) | 233 Hz (A#3) / 221 Hz (A3) / 208 Hz (G#3) |
| Spectral centroid (start / middle / end) | 346 Hz / 221 Hz / 209 Hz |
| Spectral rolloff 85% (start / middle / end) | 280 Hz / 258 Hz / 248 Hz |
| Spectral flatness (start / middle / end) | 0.006 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 2.2% / 0.1% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## input_off.click

Candidate. [input_off.click.wav](input_off.click.wav) · [input_off.click.png](input_off.click.png)

![input_off.click](input_off.click.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -7.4 dBFS |
| RMS | -20.0 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.5 dB |
| Attack (10 to 90% of peak) | 1.11 ms |
| Decay to -20 dB | 25.1 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0022 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 880 per second |
| Dominant frequency (start / middle / end) | 184 Hz (F#3) / 170 Hz (F3) / 157 Hz (D#3) |
| Spectral centroid (start / middle / end) | 311 Hz / 170 Hz / 158 Hz |
| Spectral rolloff 85% (start / middle / end) | 226 Hz / 205 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 1.9% / 0.4% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## input_on.toggle

Candidate. [input_on.toggle.wav](input_on.toggle.wav) · [input_on.toggle.png](input_on.toggle.png)

![input_on.toggle](input_on.toggle.png)

| Metric | Value |
| --- | --- |
| Length | 65.0 ms (2867 frames at 44100 Hz, mono) |
| Peak | -16.2 dBFS |
| RMS | -30.6 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.4 dB |
| Attack (10 to 90% of peak) | 1.68 ms |
| Decay to -20 dB | 42.7 ms |
| Decay to -60 dB | 62.0 ms |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2277 per second |
| Dominant frequency (start / middle / end) | 900 Hz (A5) / 1350 Hz (E6) / 1350 Hz (E6) |
| Spectral centroid (start / middle / end) | 932 Hz / 1398 Hz / 1398 Hz |
| Spectral rolloff 85% (start / middle / end) | 937 Hz / 1432 Hz / 1389 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.079 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## input_off.toggle

Candidate. [input_off.toggle.wav](input_off.toggle.wav) · [input_off.toggle.png](input_off.toggle.png)

![input_off.toggle](input_off.toggle.png)

| Metric | Value |
| --- | --- |
| Length | 65.0 ms (2867 frames at 44100 Hz, mono) |
| Peak | -14.8 dBFS |
| RMS | -28.9 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.1 dB |
| Attack (10 to 90% of peak) | 2.02 ms |
| Decay to -20 dB | 42.4 ms |
| Decay to -60 dB | 61.4 ms |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1292 per second |
| Dominant frequency (start / middle / end) | 760 Hz (F#5) / 559 Hz (C#5) / 560 Hz (C#5) |
| Spectral centroid (start / middle / end) | 787 Hz / 581 Hz / 580 Hz |
| Spectral rolloff 85% (start / middle / end) | 797 Hz / 646 Hz / 592 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.079 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## part_place.chirp

Candidate. [part_place.chirp.wav](part_place.chirp.wav) · [part_place.chirp.png](part_place.chirp.png)

![part_place.chirp](part_place.chirp.png)

| Metric | Value |
| --- | --- |
| Length | 100.0 ms (4410 frames at 44100 Hz, mono) |
| Peak | -11.1 dBFS |
| RMS | -22.8 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.7 dB |
| Attack (10 to 90% of peak) | 2.11 ms |
| Decay to -20 dB | 64.9 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1220 per second |
| Dominant frequency (start / middle / end) | 708 Hz (F5) / 608 Hz (D#5) / 523 Hz (C5) |
| Spectral centroid (start / middle / end) | 721 Hz / 610 Hz / 524 Hz |
| Spectral rolloff 85% (start / middle / end) | 732 Hz / 635 Hz / 549 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.122 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## part_place.thunk

Candidate. [part_place.thunk.wav](part_place.thunk.wav) · [part_place.thunk.png](part_place.thunk.png)

![part_place.thunk](part_place.thunk.png)

| Metric | Value |
| --- | --- |
| Length | 120.0 ms (5292 frames at 44100 Hz, mono) |
| Peak | -4.0 dBFS |
| RMS | -17.2 dBFS |
| Loudness (A-weighted RMS, active part) | -25.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -25.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.3 dB |
| Attack (10 to 90% of peak) | 3.51 ms |
| Decay to -20 dB | 70.9 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 533 per second |
| Dominant frequency (start / middle / end) | 200 Hz (G3) / 165 Hz (E3) / 135 Hz (C#3) |
| Spectral centroid (start / middle / end) | 251 Hz / 181 Hz / 137 Hz |
| Spectral rolloff 85% (start / middle / end) | 388 Hz / 194 Hz / 151 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.146 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## part_place.tock

Candidate. [part_place.tock.wav](part_place.tock.wav) · [part_place.tock.png](part_place.tock.png)

![part_place.tock](part_place.tock.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -5.8 dBFS |
| RMS | -22.1 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 16.2 dB |
| Attack (10 to 90% of peak) | 3.13 ms |
| Decay to -20 dB | 25.6 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1000 per second |
| Dominant frequency (start / middle / end) | 502 Hz (B4) / 464 Hz (A#4) / 430 Hz (A4) |
| Spectral centroid (start / middle / end) | 582 Hz / 483 Hz / 446 Hz |
| Spectral rolloff 85% (start / middle / end) | 549 Hz / 495 Hz / 463 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## part_pickup.lift

Candidate. [part_pickup.lift.wav](part_pickup.lift.wav) · [part_pickup.lift.png](part_pickup.lift.png)

![part_pickup.lift](part_pickup.lift.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -17.1 dBFS |
| RMS | -26.4 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 9.3 dB |
| Attack (10 to 90% of peak) | 1.47 ms |
| Decay to -20 dB | 64.1 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1086 per second |
| Dominant frequency (start / middle / end) | 454 Hz (A#4) / 532 Hz (C5) / 624 Hz (D#5) |
| Spectral centroid (start / middle / end) | 453 Hz / 531 Hz / 623 Hz |
| Spectral rolloff 85% (start / middle / end) | 484 Hz / 560 Hz / 657 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## part_pickup.pluck

Candidate. [part_pickup.pluck.wav](part_pickup.pluck.wav) · [part_pickup.pluck.png](part_pickup.pluck.png)

![part_pickup.pluck](part_pickup.pluck.png)

| Metric | Value |
| --- | --- |
| Length | 60.0 ms (2646 frames at 44100 Hz, mono) |
| Peak | -11.7 dBFS |
| RMS | -23.9 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.2 dB |
| Attack (10 to 90% of peak) | 2.18 ms |
| Decay to -20 dB | 39.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 967 per second |
| Dominant frequency (start / middle / end) | 277 Hz (C#4) / 313 Hz (D#4) / 354 Hz (F4) |
| Spectral centroid (start / middle / end) | 675 Hz / 407 Hz / 382 Hz |
| Spectral rolloff 85% (start / middle / end) | 323 Hz / 345 Hz / 388 Hz |
| Spectral flatness (start / middle / end) | 0.029 / 0.008 / 0.002 |
| Energy above 12 kHz / below 60 Hz | 0.7% / 0.4% |
| Picture | 960 x 532 px, 0.073 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## part_pickup.snap

Candidate. [part_pickup.snap.wav](part_pickup.snap.wav) · [part_pickup.snap.png](part_pickup.snap.png)

![part_pickup.snap](part_pickup.snap.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -15.3 dBFS |
| RMS | -28.4 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.1 dB |
| Attack (10 to 90% of peak) | 1.81 ms |
| Decay to -20 dB | 27.8 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1600 per second |
| Dominant frequency (start / middle / end) | 638 Hz (D#5) / 727 Hz (F#5) / 827 Hz (G#5) |
| Spectral centroid (start / middle / end) | 671 Hz / 751 Hz / 855 Hz |
| Spectral rolloff 85% (start / middle / end) | 678 Hz / 764 Hz / 872 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.3% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## part_drop.lift

Candidate. [part_drop.lift.wav](part_drop.lift.wav) · [part_drop.lift.png](part_drop.lift.png)

![part_drop.lift](part_drop.lift.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -18.6 dBFS |
| RMS | -28.0 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 9.4 dB |
| Attack (10 to 90% of peak) | 1.56 ms |
| Decay to -20 dB | 64.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1086 per second |
| Dominant frequency (start / middle / end) | 630 Hz (D#5) / 537 Hz (C5) / 459 Hz (A#4) |
| Spectral centroid (start / middle / end) | 631 Hz / 538 Hz / 460 Hz |
| Spectral rolloff 85% (start / middle / end) | 657 Hz / 571 Hz / 484 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## part_drop.pluck

Candidate. [part_drop.pluck.wav](part_drop.pluck.wav) · [part_drop.pluck.png](part_drop.pluck.png)

![part_drop.pluck](part_drop.pluck.png)

| Metric | Value |
| --- | --- |
| Length | 60.0 ms (2646 frames at 44100 Hz, mono) |
| Peak | -12.8 dBFS |
| RMS | -23.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.9 dB |
| Attack (10 to 90% of peak) | 1.88 ms |
| Decay to -20 dB | 46.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0004 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 900 per second |
| Dominant frequency (start / middle / end) | 303 Hz (D#4) / 253 Hz (B3) / 211 Hz (G#3) |
| Spectral centroid (start / middle / end) | 414 Hz / 284 Hz / 219 Hz |
| Spectral rolloff 85% (start / middle / end) | 345 Hz / 291 Hz / 248 Hz |
| Spectral flatness (start / middle / end) | 0.009 / 0.002 / 0.001 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.1% |
| Picture | 960 x 532 px, 0.073 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## part_drop.snap

Candidate. [part_drop.snap.wav](part_drop.snap.wav) · [part_drop.snap.png](part_drop.snap.png)

![part_drop.snap](part_drop.snap.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -16.0 dBFS |
| RMS | -29.6 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 1.70 ms |
| Decay to -20 dB | 27.0 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1600 per second |
| Dominant frequency (start / middle / end) | 846 Hz (G#5) / 744 Hz (F#5) / 653 Hz (E5) |
| Spectral centroid (start / middle / end) | 893 Hz / 773 Hz / 679 Hz |
| Spectral rolloff 85% (start / middle / end) | 894 Hz / 786 Hz / 700 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.3% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## part_delete.fall

Candidate. [part_delete.fall.wav](part_delete.fall.wav) · [part_delete.fall.png](part_delete.fall.png)

![part_delete.fall](part_delete.fall.png)

| Metric | Value |
| --- | --- |
| Length | 120.0 ms (5292 frames at 44100 Hz, mono) |
| Peak | -11.3 dBFS |
| RMS | -21.8 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.5 dB |
| Attack (10 to 90% of peak) | 1.54 ms |
| Decay to -20 dB | 91.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 883 per second |
| Dominant frequency (start / middle / end) | 602 Hz (D5) / 434 Hz (A4) / 313 Hz (D#4) |
| Spectral centroid (start / middle / end) | 603 Hz / 435 Hz / 314 Hz |
| Spectral rolloff 85% (start / middle / end) | 635 Hz / 463 Hz / 334 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.146 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## part_delete.crumple

Candidate. [part_delete.crumple.wav](part_delete.crumple.wav) · [part_delete.crumple.png](part_delete.crumple.png)

![part_delete.crumple](part_delete.crumple.png)

| Metric | Value |
| --- | --- |
| Length | 130.0 ms (5733 frames at 44100 Hz, mono) |
| Peak | -4.0 dBFS |
| RMS | -20.1 dBFS |
| Loudness (A-weighted RMS, active part) | -24.9 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.9 dBFS (bus gain 0.0 dB) |
| Crest factor | 16.1 dB |
| Attack (10 to 90% of peak) | 3.38 ms |
| Decay to -20 dB | 81.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0012 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 8231 per second |
| Dominant frequency (start / middle / end) | 178 Hz (F3) / 137 Hz (C#3) / 152 Hz (D#3) |
| Spectral centroid (start / middle / end) | 1443 Hz / 2333 Hz / 4022 Hz |
| Spectral rolloff 85% (start / middle / end) | 2444 Hz / 4382 Hz / 7946 Hz |
| Spectral flatness (start / middle / end) | 0.091 / 0.156 / 0.267 |
| Energy above 12 kHz / below 60 Hz | 2.9% / 1.2% |
| Picture | 960 x 532 px, 0.159 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## part_delete.pop

Candidate. [part_delete.pop.wav](part_delete.pop.wav) · [part_delete.pop.png](part_delete.pop.png)

![part_delete.pop](part_delete.pop.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -8.5 dBFS |
| RMS | -23.3 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.8 dB |
| Attack (10 to 90% of peak) | 2.90 ms |
| Decay to -20 dB | 31.0 ms |
| Decay to -60 dB | 65.9 ms |
| DC offset | -0.0006 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1086 per second |
| Dominant frequency (start / middle / end) | 767 Hz (G5) / 540 Hz (C#5) / 380 Hz (F#4) |
| Spectral centroid (start / middle / end) | 832 Hz / 566 Hz / 397 Hz |
| Spectral rolloff 85% (start / middle / end) | 818 Hz / 581 Hz / 420 Hz |
| Spectral flatness (start / middle / end) | 0.004 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## part_delete_many.hit

Candidate. [part_delete_many.hit.wav](part_delete_many.hit.wav) · [part_delete_many.hit.png](part_delete_many.hit.png)

![part_delete_many.hit](part_delete_many.hit.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -10.6 dBFS |
| RMS | -24.4 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.9 dB |
| Attack (10 to 90% of peak) | 2.09 ms |
| Decay to -20 dB | 32.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2120 per second |
| Dominant frequency (start / middle / end) | 299 Hz (D4) / 240 Hz (B3) / 193 Hz (G3) |
| Spectral centroid (start / middle / end) | 662 Hz / 596 Hz / 440 Hz |
| Spectral rolloff 85% (start / middle / end) | 355 Hz / 291 Hz / 248 Hz |
| Spectral flatness (start / middle / end) | 0.027 / 0.026 / 0.018 |
| Energy above 12 kHz / below 60 Hz | 0.9% / 0.2% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## part_delete_many.cascade

Candidate. [part_delete_many.cascade.wav](part_delete_many.cascade.wav) · [part_delete_many.cascade.png](part_delete_many.cascade.png)

![part_delete_many.cascade](part_delete_many.cascade.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -4.0 dBFS |
| RMS | -16.8 dBFS |
| Loudness (A-weighted RMS, active part) | -25.2 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -25.2 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.8 dB |
| Attack (10 to 90% of peak) | 2.00 ms |
| Decay to -20 dB | 164.9 ms |
| Decay to -60 dB | 196.0 ms |
| DC offset | +0.0010 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1350 per second |
| Dominant frequency (start / middle / end) | 247 Hz (B3) / 193 Hz (G3) / 151 Hz (D3) |
| Spectral centroid (start / middle / end) | 328 Hz / 267 Hz / 211 Hz |
| Spectral rolloff 85% (start / middle / end) | 280 Hz / 226 Hz / 183 Hz |
| Spectral flatness (start / middle / end) | 0.006 / 0.005 / 0.004 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.2% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## part_delete_many.cascade_clean

Candidate. [part_delete_many.cascade_clean.wav](part_delete_many.cascade_clean.wav) · [part_delete_many.cascade_clean.png](part_delete_many.cascade_clean.png)

![part_delete_many.cascade_clean](part_delete_many.cascade_clean.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -9.7 dBFS |
| RMS | -21.3 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.6 dB |
| Attack (10 to 90% of peak) | 2.20 ms |
| Decay to -20 dB | 132.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 900 per second |
| Dominant frequency (start / middle / end) | 560 Hz (C#5) / 469 Hz (A#4) / 366 Hz (F#4) |
| Spectral centroid (start / middle / end) | 581 Hz / 452 Hz / 364 Hz |
| Spectral rolloff 85% (start / middle / end) | 614 Hz / 484 Hz / 388 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## select.tick

Candidate. [select.tick.wav](select.tick.wav) · [select.tick.png](select.tick.png)

![select.tick](select.tick.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -18.7 dBFS |
| RMS | -30.9 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.2 dB |
| Attack (10 to 90% of peak) | 1.88 ms |
| Decay to -20 dB | 18.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2450 per second |
| Dominant frequency (start / middle / end) | 1277 Hz (D#6) / 1229 Hz (D#6) / 1184 Hz (D6) |
| Spectral centroid (start / middle / end) | 1278 Hz / 1231 Hz / 1185 Hz |
| Spectral rolloff 85% (start / middle / end) | 1324 Hz / 1281 Hz / 1238 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## select.tap

Candidate. [select.tap.wav](select.tap.wav) · [select.tap.png](select.tap.png)

![select.tap](select.tap.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -10.6 dBFS |
| RMS | -22.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.2 dB |
| Attack (10 to 90% of peak) | 2.04 ms |
| Decay to -20 dB | 21.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 760 per second |
| Dominant frequency (start / middle / end) | 269 Hz (C#4) / 250 Hz (B3) / 232 Hz (A#3) |
| Spectral centroid (start / middle / end) | 298 Hz / 251 Hz / 233 Hz |
| Spectral rolloff 85% (start / middle / end) | 312 Hz / 291 Hz / 269 Hz |
| Spectral flatness (start / middle / end) | 0.002 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## select.click

Candidate. [select.click.wav](select.click.wav) · [select.click.png](select.click.png)

![select.click](select.click.png)

| Metric | Value |
| --- | --- |
| Length | 30.0 ms (1323 frames at 44100 Hz, mono) |
| Peak | -17.1 dBFS |
| RMS | -31.7 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.6 dB |
| Attack (10 to 90% of peak) | 2.02 ms |
| Decay to -20 dB | 10.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3933 per second |
| Dominant frequency (start / middle / end) | 1670 Hz (G#6) / 1617 Hz (G#6) / 1563 Hz (G6) |
| Spectral centroid (start / middle / end) | 2173 Hz / 1728 Hz / 1620 Hz |
| Spectral rolloff 85% (start / middle / end) | 1766 Hz / 1701 Hz / 1647 Hz |
| Spectral flatness (start / middle / end) | 0.026 / 0.004 / 0.001 |
| Energy above 12 kHz / below 60 Hz | 4.7% / 0.0% |
| Picture | 960 x 532 px, 0.037 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## box_select.sweep

Candidate. [box_select.sweep.wav](box_select.sweep.wav) · [box_select.sweep.png](box_select.sweep.png)

![box_select.sweep](box_select.sweep.png)

| Metric | Value |
| --- | --- |
| Length | 100.0 ms (4410 frames at 44100 Hz, mono) |
| Peak | -12.2 dBFS |
| RMS | -21.8 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 9.6 dB |
| Attack (10 to 90% of peak) | 2.06 ms |
| Decay to -20 dB | 93.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1460 per second |
| Dominant frequency (start / middle / end) | 559 Hz (C#5) / 702 Hz (F5) / 883 Hz (A5) |
| Spectral centroid (start / middle / end) | 557 Hz / 788 Hz / 889 Hz |
| Spectral rolloff 85% (start / middle / end) | 581 Hz / 1001 Hz / 926 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.122 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## box_select.swish

Candidate. [box_select.swish.wav](box_select.swish.wav) · [box_select.swish.png](box_select.swish.png)

![box_select.swish](box_select.swish.png)

| Metric | Value |
| --- | --- |
| Length | 120.0 ms (5292 frames at 44100 Hz, mono) |
| Peak | -8.1 dBFS |
| RMS | -20.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.5 dB |
| Attack (10 to 90% of peak) | 56.33 ms |
| Decay to -20 dB | 50.1 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0026 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 6600 per second |
| Dominant frequency (start / middle / end) | 908 Hz (A#5) / 331 Hz (E4) / 329 Hz (E4) |
| Spectral centroid (start / middle / end) | 3671 Hz / 635 Hz / 929 Hz |
| Spectral rolloff 85% (start / middle / end) | 7020 Hz / 398 Hz / 431 Hz |
| Spectral flatness (start / middle / end) | 0.229 / 0.022 / 0.043 |
| Energy above 12 kHz / below 60 Hz | 2.7% / 1.5% |
| Picture | 960 x 532 px, 0.146 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## box_select.chime

Candidate. [box_select.chime.wav](box_select.chime.wav) · [box_select.chime.png](box_select.chime.png)

![box_select.chime](box_select.chime.png)

| Metric | Value |
| --- | --- |
| Length | 140.0 ms (6174 frames at 44100 Hz, mono) |
| Peak | -12.3 dBFS |
| RMS | -23.5 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.2 dB |
| Attack (10 to 90% of peak) | 42.27 ms |
| Decay to -20 dB | 62.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1900 per second |
| Dominant frequency (start / middle / end) | 700 Hz (F5) / 1050 Hz (C6) / 1050 Hz (C6) |
| Spectral centroid (start / middle / end) | 701 Hz / 1027 Hz / 1050 Hz |
| Spectral rolloff 85% (start / middle / end) | 711 Hz / 1066 Hz / 1066 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.171 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## copy.blips

Candidate. [copy.blips.wav](copy.blips.wav) · [copy.blips.png](copy.blips.png)

![copy.blips](copy.blips.png)

| Metric | Value |
| --- | --- |
| Length | 110.0 ms (4851 frames at 44100 Hz, mono) |
| Peak | -12.5 dBFS |
| RMS | -23.5 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.0 dB |
| Attack (10 to 90% of peak) | 1.56 ms |
| Decay to -20 dB | 36.2 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1782 per second |
| Dominant frequency (start / middle / end) | 700 Hz (F5) / 1050 Hz (C6) / 1050 Hz (C6) |
| Spectral centroid (start / middle / end) | 700 Hz / 1049 Hz / 1050 Hz |
| Spectral rolloff 85% (start / middle / end) | 721 Hz / 1077 Hz / 1066 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.134 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## copy.ticks

Candidate. [copy.ticks.wav](copy.ticks.wav) · [copy.ticks.png](copy.ticks.png)

![copy.ticks](copy.ticks.png)

| Metric | Value |
| --- | --- |
| Length | 95.0 ms (4190 frames at 44100 Hz, mono) |
| Peak | -6.8 dBFS |
| RMS | -19.0 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.2 dB |
| Attack (10 to 90% of peak) | 2.06 ms |
| Decay to -20 dB | 26.1 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1074 per second |
| Dominant frequency (start / middle / end) | 322 Hz (E4) / 415 Hz (G#4) / 395 Hz (G4) |
| Spectral centroid (start / middle / end) | 343 Hz / 631 Hz / 396 Hz |
| Spectral rolloff 85% (start / middle / end) | 345 Hz / 474 Hz / 420 Hz |
| Spectral flatness (start / middle / end) | 0.002 / 0.017 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.3% / 0.0% |
| Picture | 960 x 532 px, 0.116 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## copy.snap

Candidate. [copy.snap.wav](copy.snap.wav) · [copy.snap.png](copy.snap.png)

![copy.snap](copy.snap.png)

| Metric | Value |
| --- | --- |
| Length | 95.0 ms (4190 frames at 44100 Hz, mono) |
| Peak | -10.0 dBFS |
| RMS | -24.3 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.3 dB |
| Attack (10 to 90% of peak) | 1.77 ms |
| Decay to -20 dB | 67.1 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2358 per second |
| Dominant frequency (start / middle / end) | 880 Hz (A5) / 1320 Hz (E6) / 1320 Hz (E6) |
| Spectral centroid (start / middle / end) | 922 Hz / 1367 Hz / 1368 Hz |
| Spectral rolloff 85% (start / middle / end) | 904 Hz / 1367 Hz / 1346 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.4% / 0.0% |
| Picture | 960 x 532 px, 0.116 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## paste.blips

Candidate. [paste.blips.wav](paste.blips.wav) · [paste.blips.png](paste.blips.png)

![paste.blips](paste.blips.png)

| Metric | Value |
| --- | --- |
| Length | 130.0 ms (5733 frames at 44100 Hz, mono) |
| Peak | -12.4 dBFS |
| RMS | -23.4 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.0 dB |
| Attack (10 to 90% of peak) | 1.88 ms |
| Decay to -20 dB | 100.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1677 per second |
| Dominant frequency (start / middle / end) | 1050 Hz (C6) / 700 Hz (F5) / 700 Hz (F5) |
| Spectral centroid (start / middle / end) | 1050 Hz / 700 Hz / 700 Hz |
| Spectral rolloff 85% (start / middle / end) | 1066 Hz / 721 Hz / 711 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.159 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## paste.thump

Candidate. [paste.thump.wav](paste.thump.wav) · [paste.thump.png](paste.thump.png)

![paste.thump](paste.thump.png)

| Metric | Value |
| --- | --- |
| Length | 145.0 ms (6395 frames at 44100 Hz, mono) |
| Peak | -4.0 dBFS |
| RMS | -17.4 dBFS |
| Loudness (A-weighted RMS, active part) | -25.7 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -25.7 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.4 dB |
| Attack (10 to 90% of peak) | 48.57 ms |
| Decay to -20 dB | 59.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 593 per second |
| Dominant frequency (start / middle / end) | 404 Hz (G#4) / 177 Hz (F3) / 138 Hz (C#3) |
| Spectral centroid (start / middle / end) | 417 Hz / 201 Hz / 144 Hz |
| Spectral rolloff 85% (start / middle / end) | 420 Hz / 205 Hz / 151 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.1% |
| Picture | 960 x 532 px, 0.177 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## paste.snap

Candidate. [paste.snap.wav](paste.snap.wav) · [paste.snap.png](paste.snap.png)

![paste.snap](paste.snap.png)

| Metric | Value |
| --- | --- |
| Length | 105.0 ms (4631 frames at 44100 Hz, mono) |
| Peak | -10.2 dBFS |
| RMS | -24.1 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.9 dB |
| Attack (10 to 90% of peak) | 1.84 ms |
| Decay to -20 dB | 32.4 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2285 per second |
| Dominant frequency (start / middle / end) | 1320 Hz (E6) / 880 Hz (A5) / 880 Hz (A5) |
| Spectral centroid (start / middle / end) | 1373 Hz / 913 Hz / 912 Hz |
| Spectral rolloff 85% (start / middle / end) | 1335 Hz / 915 Hz / 904 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.3% / 0.0% |
| Picture | 960 x 532 px, 0.128 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## undo.sweep

Candidate. [undo.sweep.wav](undo.sweep.wav) · [undo.sweep.png](undo.sweep.png)

![undo.sweep](undo.sweep.png)

| Metric | Value |
| --- | --- |
| Length | 100.0 ms (4410 frames at 44100 Hz, mono) |
| Peak | -13.0 dBFS |
| RMS | -23.3 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.3 dB |
| Attack (10 to 90% of peak) | 1.68 ms |
| Decay to -20 dB | 80.1 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1380 per second |
| Dominant frequency (start / middle / end) | 826 Hz (G#5) / 689 Hz (F5) / 574 Hz (D5) |
| Spectral centroid (start / middle / end) | 828 Hz / 690 Hz / 576 Hz |
| Spectral rolloff 85% (start / middle / end) | 851 Hz / 711 Hz / 603 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.122 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## undo.whoosh

Candidate. [undo.whoosh.wav](undo.whoosh.wav) · [undo.whoosh.png](undo.whoosh.png)

![undo.whoosh](undo.whoosh.png)

| Metric | Value |
| --- | --- |
| Length | 90.0 ms (3969 frames at 44100 Hz, mono) |
| Peak | -7.9 dBFS |
| RMS | -19.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.8 dB |
| Attack (10 to 90% of peak) | 13.29 ms |
| Decay to -20 dB | 59.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0008 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2600 per second |
| Dominant frequency (start / middle / end) | 370 Hz (F#4) / 318 Hz (D#4) / 272 Hz (C#4) |
| Spectral centroid (start / middle / end) | 902 Hz / 687 Hz / 762 Hz |
| Spectral rolloff 85% (start / middle / end) | 463 Hz / 355 Hz / 323 Hz |
| Spectral flatness (start / middle / end) | 0.037 / 0.027 / 0.034 |
| Energy above 12 kHz / below 60 Hz | 0.7% / 0.2% |
| Picture | 960 x 532 px, 0.110 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## undo.steps

Candidate. [undo.steps.wav](undo.steps.wav) · [undo.steps.png](undo.steps.png)

![undo.steps](undo.steps.png)

| Metric | Value |
| --- | --- |
| Length | 105.0 ms (4631 frames at 44100 Hz, mono) |
| Peak | -9.5 dBFS |
| RMS | -22.3 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.8 dB |
| Attack (10 to 90% of peak) | 2.00 ms |
| Decay to -20 dB | 36.8 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1295 per second |
| Dominant frequency (start / middle / end) | 760 Hz (F#5) / 570 Hz (C#5) / 570 Hz (C#5) |
| Spectral centroid (start / middle / end) | 788 Hz / 590 Hz / 591 Hz |
| Spectral rolloff 85% (start / middle / end) | 775 Hz / 603 Hz / 592 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.128 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## redo.sweep

Candidate. [redo.sweep.wav](redo.sweep.wav) · [redo.sweep.png](redo.sweep.png)

![redo.sweep](redo.sweep.png)

| Metric | Value |
| --- | --- |
| Length | 100.0 ms (4410 frames at 44100 Hz, mono) |
| Peak | -11.3 dBFS |
| RMS | -21.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.3 dB |
| Attack (10 to 90% of peak) | 2.00 ms |
| Decay to -20 dB | 80.1 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1380 per second |
| Dominant frequency (start / middle / end) | 567 Hz (C#5) / 680 Hz (F5) / 816 Hz (G#5) |
| Spectral centroid (start / middle / end) | 566 Hz / 679 Hz / 814 Hz |
| Spectral rolloff 85% (start / middle / end) | 592 Hz / 700 Hz / 840 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.122 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## redo.whoosh

Candidate. [redo.whoosh.wav](redo.whoosh.wav) · [redo.whoosh.png](redo.whoosh.png)

![redo.whoosh](redo.whoosh.png)

| Metric | Value |
| --- | --- |
| Length | 90.0 ms (3969 frames at 44100 Hz, mono) |
| Peak | -8.1 dBFS |
| RMS | -18.0 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 9.8 dB |
| Attack (10 to 90% of peak) | 2.36 ms |
| Decay to -20 dB | 77.0 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0011 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3600 per second |
| Dominant frequency (start / middle / end) | 269 Hz (C#4) / 315 Hz (D#4) / 368 Hz (F#4) |
| Spectral centroid (start / middle / end) | 465 Hz / 1295 Hz / 1546 Hz |
| Spectral rolloff 85% (start / middle / end) | 291 Hz / 1604 Hz / 2347 Hz |
| Spectral flatness (start / middle / end) | 0.013 / 0.068 / 0.087 |
| Energy above 12 kHz / below 60 Hz | 0.9% / 0.3% |
| Picture | 960 x 532 px, 0.110 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## redo.steps

Candidate. [redo.steps.wav](redo.steps.wav) · [redo.steps.png](redo.steps.png)

![redo.steps](redo.steps.png)

| Metric | Value |
| --- | --- |
| Length | 105.0 ms (4631 frames at 44100 Hz, mono) |
| Peak | -9.7 dBFS |
| RMS | -22.5 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.9 dB |
| Attack (10 to 90% of peak) | 1.86 ms |
| Decay to -20 dB | 81.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1371 per second |
| Dominant frequency (start / middle / end) | 570 Hz (C#5) / 760 Hz (F#5) / 760 Hz (F#5) |
| Spectral centroid (start / middle / end) | 591 Hz / 786 Hz / 787 Hz |
| Spectral rolloff 85% (start / middle / end) | 592 Hz / 786 Hz / 775 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.128 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## undo_empty.dull

Candidate. [undo_empty.dull.wav](undo_empty.dull.wav) · [undo_empty.dull.png](undo_empty.dull.png)

![undo_empty.dull](undo_empty.dull.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -6.6 dBFS |
| RMS | -17.2 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.6 dB |
| Attack (10 to 90% of peak) | 4.72 ms |
| Decay to -20 dB | 45.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0040 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 286 per second |
| Dominant frequency (start / middle / end) | 143 Hz (D3) / 129 Hz (C3) / 116 Hz (A#2) |
| Spectral centroid (start / middle / end) | 162 Hz / 136 Hz / 117 Hz |
| Spectral rolloff 85% (start / middle / end) | 183 Hz / 161 Hz / 140 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.8% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## undo_empty.bump

Candidate. [undo_empty.bump.wav](undo_empty.bump.wav) · [undo_empty.bump.png](undo_empty.bump.png)

![undo_empty.bump](undo_empty.bump.png)

| Metric | Value |
| --- | --- |
| Length | 75.0 ms (3308 frames at 44100 Hz, mono) |
| Peak | -10.0 dBFS |
| RMS | -20.5 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.5 dB |
| Attack (10 to 90% of peak) | 2.45 ms |
| Decay to -20 dB | 49.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0007 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 400 per second |
| Dominant frequency (start / middle / end) | 232 Hz (A#3) / 201 Hz (G3) / 177 Hz (F3) |
| Spectral centroid (start / middle / end) | 232 Hz / 202 Hz / 180 Hz |
| Spectral rolloff 85% (start / middle / end) | 258 Hz / 237 Hz / 205 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.1% |
| Picture | 960 x 532 px, 0.091 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## undo_empty.muffled

Candidate. [undo_empty.muffled.wav](undo_empty.muffled.wav) · [undo_empty.muffled.png](undo_empty.muffled.png)

![undo_empty.muffled](undo_empty.muffled.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -9.5 dBFS |
| RMS | -23.0 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 1.61 ms |
| Decay to -20 dB | 46.8 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0042 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1657 per second |
| Dominant frequency (start / middle / end) | 171 Hz (F3) / 163 Hz (E3) / 155 Hz (D#3) |
| Spectral centroid (start / middle / end) | 572 Hz / 380 Hz / 319 Hz |
| Spectral rolloff 85% (start / middle / end) | 635 Hz / 205 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.024 / 0.014 / 0.012 |
| Energy above 12 kHz / below 60 Hz | 0.6% / 1.7% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## button_click.sine

Candidate. [button_click.sine.wav](button_click.sine.wav) · [button_click.sine.png](button_click.sine.png)

![button_click.sine](button_click.sine.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -18.4 dBFS |
| RMS | -31.3 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.9 dB |
| Attack (10 to 90% of peak) | 0.79 ms |
| Decay to -20 dB | 20.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2240 per second |
| Dominant frequency (start / middle / end) | 1248 Hz (D#6) / 1142 Hz (D6) / 1046 Hz (C6) |
| Spectral centroid (start / middle / end) | 1250 Hz / 1145 Hz / 1048 Hz |
| Spectral rolloff 85% (start / middle / end) | 1292 Hz / 1195 Hz / 1098 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## button_click.knock

Candidate. [button_click.knock.wav](button_click.knock.wav) · [button_click.knock.png](button_click.knock.png)

![button_click.knock](button_click.knock.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -6.3 dBFS |
| RMS | -20.6 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.3 dB |
| Attack (10 to 90% of peak) | 0.79 ms |
| Decay to -20 dB | 22.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0045 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 520 per second |
| Dominant frequency (start / middle / end) | 192 Hz (G3) / 175 Hz (F3) / 159 Hz (D#3) |
| Spectral centroid (start / middle / end) | 283 Hz / 176 Hz / 160 Hz |
| Spectral rolloff 85% (start / middle / end) | 237 Hz / 215 Hz / 194 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.5% / 1.5% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## button_click.chirp

Candidate. [button_click.chirp.wav](button_click.chirp.wav) · [button_click.chirp.png](button_click.chirp.png)

![button_click.chirp](button_click.chirp.png)

| Metric | Value |
| --- | --- |
| Length | 60.0 ms (2646 frames at 44100 Hz, mono) |
| Peak | -15.9 dBFS |
| RMS | -29.2 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.4 dB |
| Attack (10 to 90% of peak) | 1.50 ms |
| Decay to -20 dB | 26.9 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1900 per second |
| Dominant frequency (start / middle / end) | 762 Hz (G5) / 914 Hz (A#5) / 1096 Hz (C#6) |
| Spectral centroid (start / middle / end) | 776 Hz / 929 Hz / 1112 Hz |
| Spectral rolloff 85% (start / middle / end) | 797 Hz / 947 Hz / 1130 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.073 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## button_hover.sine

Candidate. [button_hover.sine.wav](button_hover.sine.wav) · [button_hover.sine.png](button_hover.sine.png)

![button_hover.sine](button_hover.sine.png)

| Metric | Value |
| --- | --- |
| Length | 45.0 ms (1985 frames at 44100 Hz, mono) |
| Peak | -23.3 dBFS |
| RMS | -33.7 dBFS |
| Loudness (A-weighted RMS, active part) | -32.5 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -32.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.4 dB |
| Attack (10 to 90% of peak) | 4.76 ms |
| Decay to -20 dB | 27.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3599 per second |
| Dominant frequency (start / middle / end) | 1800 Hz (A6) / 1800 Hz (A6) / 1800 Hz (A6) |
| Spectral centroid (start / middle / end) | 1800 Hz / 1800 Hz / 1800 Hz |
| Spectral rolloff 85% (start / middle / end) | 1852 Hz / 1841 Hz / 1841 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.055 ms per pixel, amplitude scale +-0.1 |
| File | candidate (no file) |

No warnings.

## button_hover.air

Candidate. [button_hover.air.wav](button_hover.air.wav) · [button_hover.air.png](button_hover.air.png)

![button_hover.air](button_hover.air.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -19.2 dBFS |
| RMS | -32.1 dBFS |
| Loudness (A-weighted RMS, active part) | -32.5 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -32.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.9 dB |
| Attack (10 to 90% of peak) | 9.21 ms |
| Decay to -20 dB | 35.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0006 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 11200 per second |
| Dominant frequency (start / middle / end) | 1125 Hz (C#6) / 220 Hz (A3) / 818 Hz (G#5) |
| Spectral centroid (start / middle / end) | 4374 Hz / 3942 Hz / 4027 Hz |
| Spectral rolloff 85% (start / middle / end) | 9044 Hz / 7612 Hz / 8613 Hz |
| Spectral flatness (start / middle / end) | 0.291 / 0.255 / 0.263 |
| Energy above 12 kHz / below 60 Hz | 8.0% / 3.5% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## panel_open.whoosh

Candidate. [panel_open.whoosh.wav](panel_open.whoosh.wav) · [panel_open.whoosh.png](panel_open.whoosh.png)

![panel_open.whoosh](panel_open.whoosh.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -9.0 dBFS |
| RMS | -21.5 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 29.48 ms |
| Decay to -20 dB | 118.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0020 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 6160 per second |
| Dominant frequency (start / middle / end) | 394 Hz (G4) / 495 Hz (B4) / 603 Hz (D5) |
| Spectral centroid (start / middle / end) | 689 Hz / 2453 Hz / 2608 Hz |
| Spectral rolloff 85% (start / middle / end) | 420 Hz / 4188 Hz / 4780 Hz |
| Spectral flatness (start / middle / end) | 0.022 / 0.150 / 0.158 |
| Energy above 12 kHz / below 60 Hz | 2.3% / 1.3% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## panel_open.tick2

Candidate. [panel_open.tick2.wav](panel_open.tick2.wav) · [panel_open.tick2.png](panel_open.tick2.png)

![panel_open.tick2](panel_open.tick2.png)

| Metric | Value |
| --- | --- |
| Length | 65.0 ms (2867 frames at 44100 Hz, mono) |
| Peak | -14.0 dBFS |
| RMS | -30.3 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 16.3 dB |
| Attack (10 to 90% of peak) | 41.09 ms |
| Decay to -20 dB | 11.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1877 per second |
| Dominant frequency (start / middle / end) | 901 Hz (A5) / 1288 Hz (E6) / 1351 Hz (E6) |
| Spectral centroid (start / middle / end) | 1102 Hz / 1839 Hz / 1492 Hz |
| Spectral rolloff 85% (start / middle / end) | 937 Hz / 1712 Hz / 1389 Hz |
| Spectral flatness (start / middle / end) | 0.017 / 0.063 / 0.014 |
| Energy above 12 kHz / below 60 Hz | 1.5% / 0.1% |
| Picture | 960 x 532 px, 0.079 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## panel_open.glide

Candidate. [panel_open.glide.wav](panel_open.glide.wav) · [panel_open.glide.png](panel_open.glide.png)

![panel_open.glide](panel_open.glide.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -10.7 dBFS |
| RMS | -21.0 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.3 dB |
| Attack (10 to 90% of peak) | 16.19 ms |
| Decay to -20 dB | 138.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1300 per second |
| Dominant frequency (start / middle / end) | 503 Hz (B4) / 628 Hz (D#5) / 789 Hz (G5) |
| Spectral centroid (start / middle / end) | 502 Hz / 630 Hz / 793 Hz |
| Spectral rolloff 85% (start / middle / end) | 517 Hz / 657 Hz / 818 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## panel_close.whoosh

Candidate. [panel_close.whoosh.wav](panel_close.whoosh.wav) · [panel_close.whoosh.png](panel_close.whoosh.png)

![panel_close.whoosh](panel_close.whoosh.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -9.0 dBFS |
| RMS | -22.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 39.98 ms |
| Decay to -20 dB | 130.5 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0032 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 7140 per second |
| Dominant frequency (start / middle / end) | 632 Hz (D#5) / 456 Hz (A#4) / 249 Hz (B3) |
| Spectral centroid (start / middle / end) | 1782 Hz / 2430 Hz / 2696 Hz |
| Spectral rolloff 85% (start / middle / end) | 2627 Hz / 4296 Hz / 5006 Hz |
| Spectral flatness (start / middle / end) | 0.092 / 0.152 / 0.165 |
| Energy above 12 kHz / below 60 Hz | 2.8% / 1.9% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## panel_close.tick2

Candidate. [panel_close.tick2.wav](panel_close.tick2.wav) · [panel_close.tick2.png](panel_close.tick2.png)

![panel_close.tick2](panel_close.tick2.png)

| Metric | Value |
| --- | --- |
| Length | 65.0 ms (2867 frames at 44100 Hz, mono) |
| Peak | -17.0 dBFS |
| RMS | -30.4 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.4 dB |
| Attack (10 to 90% of peak) | 1.07 ms |
| Decay to -20 dB | 51.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1815 per second |
| Dominant frequency (start / middle / end) | 1349 Hz (E6) / 896 Hz (A5) / 900 Hz (A5) |
| Spectral centroid (start / middle / end) | 1564 Hz / 1568 Hz / 1061 Hz |
| Spectral rolloff 85% (start / middle / end) | 1389 Hz / 1335 Hz / 937 Hz |
| Spectral flatness (start / middle / end) | 0.020 / 0.062 / 0.015 |
| Energy above 12 kHz / below 60 Hz | 1.3% / 0.0% |
| Picture | 960 x 532 px, 0.079 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## panel_close.glide

Candidate. [panel_close.glide.wav](panel_close.glide.wav) · [panel_close.glide.png](panel_close.glide.png)

![panel_close.glide](panel_close.glide.png)

| Metric | Value |
| --- | --- |
| Length | 200.0 ms (8820 frames at 44100 Hz, mono) |
| Peak | -12.4 dBFS |
| RMS | -23.2 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.7 dB |
| Attack (10 to 90% of peak) | 7.98 ms |
| Decay to -20 dB | 137.7 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1300 per second |
| Dominant frequency (start / middle / end) | 814 Hz (G#5) / 645 Hz (E5) / 512 Hz (C5) |
| Spectral centroid (start / middle / end) | 810 Hz / 644 Hz / 512 Hz |
| Spectral rolloff 85% (start / middle / end) | 840 Hz / 668 Hz / 528 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.244 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## save_ok.chime

Candidate. [save_ok.chime.wav](save_ok.chime.wav) · [save_ok.chime.png](save_ok.chime.png)

![save_ok.chime](save_ok.chime.png)

| Metric | Value |
| --- | --- |
| Length | 330.0 ms (14553 frames at 44100 Hz, mono) |
| Peak | -12.6 dBFS |
| RMS | -23.6 dBFS |
| Loudness (A-weighted RMS, active part) | -23.6 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -23.6 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.0 dB |
| Attack (10 to 90% of peak) | 2.74 ms |
| Decay to -20 dB | 189.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2448 per second |
| Dominant frequency (start / middle / end) | 880 Hz (A5) / 1318 Hz (E6) / 1318 Hz (E6) |
| Spectral centroid (start / middle / end) | 967 Hz / 1258 Hz / 1299 Hz |
| Spectral rolloff 85% (start / middle / end) | 1308 Hz / 1324 Hz / 1324 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.402 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## save_ok.warm

Candidate. [save_ok.warm.wav](save_ok.warm.wav) · [save_ok.warm.png](save_ok.warm.png)

![save_ok.warm](save_ok.warm.png)

| Metric | Value |
| --- | --- |
| Length | 340.0 ms (14994 frames at 44100 Hz, mono) |
| Peak | -8.5 dBFS |
| RMS | -20.2 dBFS |
| Loudness (A-weighted RMS, active part) | -23.5 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -23.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.7 dB |
| Attack (10 to 90% of peak) | 5.62 ms |
| Decay to -20 dB | 251.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1053 per second |
| Dominant frequency (start / middle / end) | 440 Hz (A4) / 554 Hz (C#5) / 554 Hz (C#5) |
| Spectral centroid (start / middle / end) | 461 Hz / 558 Hz / 564 Hz |
| Spectral rolloff 85% (start / middle / end) | 447 Hz / 560 Hz / 560 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.415 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## save_ok.pat

Candidate. [save_ok.pat.wav](save_ok.pat.wav) · [save_ok.pat.png](save_ok.pat.png)

![save_ok.pat](save_ok.pat.png)

| Metric | Value |
| --- | --- |
| Length | 350.0 ms (15435 frames at 44100 Hz, mono) |
| Peak | -4.4 dBFS |
| RMS | -19.9 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 15.5 dB |
| Attack (10 to 90% of peak) | 2.09 ms |
| Decay to -20 dB | 160.0 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1234 per second |
| Dominant frequency (start / middle / end) | 320 Hz (D#4) / 660 Hz (E5) / 660 Hz (E5) |
| Spectral centroid (start / middle / end) | 516 Hz / 658 Hz / 660 Hz |
| Spectral rolloff 85% (start / middle / end) | 668 Hz / 668 Hz / 668 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.427 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## toast_error.double

Candidate. [toast_error.double.wav](toast_error.double.wav) · [toast_error.double.png](toast_error.double.png)

![toast_error.double](toast_error.double.png)

| Metric | Value |
| --- | --- |
| Length | 430.0 ms (18963 frames at 44100 Hz, mono) |
| Peak | -3.9 dBFS |
| RMS | -15.1 dBFS |
| Loudness (A-weighted RMS, active part) | -22.0 dBFS |
| Class target | error: -22 dB +-3, at most 450 ms |
| Loudness in context (default bus volume) | -22.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.2 dB |
| Attack (10 to 90% of peak) | 3.20 ms |
| Decay to -20 dB | 291.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 567 per second |
| Dominant frequency (start / middle / end) | 314 Hz (D#4) / 281 Hz (C#4) / 259 Hz (C4) |
| Spectral centroid (start / middle / end) | 315 Hz / 282 Hz / 260 Hz |
| Spectral rolloff 85% (start / middle / end) | 323 Hz / 285 Hz / 264 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.524 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## toast_error.thud

Candidate. [toast_error.thud.wav](toast_error.thud.wav) · [toast_error.thud.png](toast_error.thud.png)

![toast_error.thud](toast_error.thud.png)

| Metric | Value |
| --- | --- |
| Length | 250.0 ms (11025 frames at 44100 Hz, mono) |
| Peak | -0.4 dBFS |
| RMS | -14.8 dBFS |
| Loudness (A-weighted RMS, active part) | -22.8 dBFS |
| Class target | error: -22 dB +-3, at most 450 ms |
| Loudness in context (default bus volume) | -22.8 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.5 dB |
| Attack (10 to 90% of peak) | 2.31 ms |
| Decay to -20 dB | 131.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 664 per second |
| Dominant frequency (start / middle / end) | 241 Hz (B3) / 206 Hz (G#3) / 176 Hz (F3) |
| Spectral centroid (start / middle / end) | 303 Hz / 214 Hz / 181 Hz |
| Spectral rolloff 85% (start / middle / end) | 248 Hz / 215 Hz / 183 Hz |
| Spectral flatness (start / middle / end) | 0.004 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.1% |
| Picture | 960 x 532 px, 0.305 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## toast_error.minor

Candidate. [toast_error.minor.wav](toast_error.minor.wav) · [toast_error.minor.png](toast_error.minor.png)

![toast_error.minor](toast_error.minor.png)

| Metric | Value |
| --- | --- |
| Length | 400.0 ms (17640 frames at 44100 Hz, mono) |
| Peak | -5.4 dBFS |
| RMS | -17.8 dBFS |
| Loudness (A-weighted RMS, active part) | -21.9 dBFS |
| Class target | error: -22 dB +-3, at most 450 ms |
| Loudness in context (default bus volume) | -21.9 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 3.56 ms |
| Decay to -20 dB | 223.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 785 per second |
| Dominant frequency (start / middle / end) | 425 Hz (G#4) / 393 Hz (G4) / 364 Hz (F#4) |
| Spectral centroid (start / middle / end) | 431 Hz / 394 Hz / 365 Hz |
| Spectral rolloff 85% (start / middle / end) | 431 Hz / 398 Hz / 371 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.488 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## toast_warning.ping

Candidate. [toast_warning.ping.wav](toast_warning.ping.wav) · [toast_warning.ping.png](toast_warning.ping.png)

![toast_warning.ping](toast_warning.ping.png)

| Metric | Value |
| --- | --- |
| Length | 340.0 ms (14994 frames at 44100 Hz, mono) |
| Peak | -10.8 dBFS |
| RMS | -22.4 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.6 dB |
| Attack (10 to 90% of peak) | 2.99 ms |
| Decay to -20 dB | 225.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1324 per second |
| Dominant frequency (start / middle / end) | 660 Hz (E5) / 660 Hz (E5) / 660 Hz (E5) |
| Spectral centroid (start / middle / end) | 660 Hz / 660 Hz / 660 Hz |
| Spectral rolloff 85% (start / middle / end) | 668 Hz / 668 Hz / 668 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.415 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## toast_warning.tap

Candidate. [toast_warning.tap.wav](toast_warning.tap.wav) · [toast_warning.tap.png](toast_warning.tap.png)

![toast_warning.tap](toast_warning.tap.png)

| Metric | Value |
| --- | --- |
| Length | 210.0 ms (9261 frames at 44100 Hz, mono) |
| Peak | -5.7 dBFS |
| RMS | -20.2 dBFS |
| Loudness (A-weighted RMS, active part) | -24.0 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -24.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.4 dB |
| Attack (10 to 90% of peak) | 1.47 ms |
| Decay to -20 dB | 167.6 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0007 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 981 per second |
| Dominant frequency (start / middle / end) | 434 Hz (A4) / 445 Hz (A4) / 428 Hz (A4) |
| Spectral centroid (start / middle / end) | 442 Hz / 687 Hz / 428 Hz |
| Spectral rolloff 85% (start / middle / end) | 441 Hz / 495 Hz / 441 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.017 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.1% |
| Picture | 960 x 532 px, 0.256 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## toast_warning.tri

Candidate. [toast_warning.tri.wav](toast_warning.tri.wav) · [toast_warning.tri.png](toast_warning.tri.png)

![toast_warning.tri](toast_warning.tri.png)

| Metric | Value |
| --- | --- |
| Length | 340.0 ms (14994 frames at 44100 Hz, mono) |
| Peak | -8.4 dBFS |
| RMS | -19.8 dBFS |
| Loudness (A-weighted RMS, active part) | -23.1 dBFS |
| Class target | ui_confirm: -24 dB +-3, at most 350 ms |
| Loudness in context (default bus volume) | -23.1 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.4 dB |
| Attack (10 to 90% of peak) | 124.24 ms |
| Decay to -20 dB | 177.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 971 per second |
| Dominant frequency (start / middle / end) | 523 Hz (C5) / 466 Hz (A#4) / 466 Hz (A#4) |
| Spectral centroid (start / middle / end) | 531 Hz / 475 Hz / 474 Hz |
| Spectral rolloff 85% (start / middle / end) | 528 Hz / 474 Hz / 474 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.415 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## title_appear.bloom

Candidate. [title_appear.bloom.wav](title_appear.bloom.wav) · [title_appear.bloom.png](title_appear.bloom.png)

![title_appear.bloom](title_appear.bloom.png)

| Metric | Value |
| --- | --- |
| Length | 1450.0 ms (63945 frames at 44100 Hz, mono) |
| Peak | -2.0 dBFS |
| RMS | -13.2 dBFS |
| Loudness (A-weighted RMS, active part) | -20.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -20.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.2 dB |
| Attack (10 to 90% of peak) | 206.96 ms |
| Decay to -20 dB | 966.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 783 per second |
| Dominant frequency (start / middle / end) | 220 Hz (A3) / 440 Hz (A4) / 440 Hz (A4) |
| Spectral centroid (start / middle / end) | 257 Hz / 432 Hz / 403 Hz |
| Spectral rolloff 85% (start / middle / end) | 330 Hz / 554 Hz / 554 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.768 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## title_appear.relay

Candidate. [title_appear.relay.wav](title_appear.relay.wav) · [title_appear.relay.png](title_appear.relay.png)

![title_appear.relay](title_appear.relay.png)

| Metric | Value |
| --- | --- |
| Length | 1450.0 ms (63945 frames at 44100 Hz, mono) |
| Peak | -1.7 dBFS |
| RMS | -15.2 dBFS |
| Loudness (A-weighted RMS, active part) | -22.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -22.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.5 dB |
| Attack (10 to 90% of peak) | 193.47 ms |
| Decay to -20 dB | 727.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 462 per second |
| Dominant frequency (start / middle / end) | 338 Hz (E4) / 220 Hz (A3) / 220 Hz (A3) |
| Spectral centroid (start / middle / end) | 332 Hz / 252 Hz / 227 Hz |
| Spectral rolloff 85% (start / middle / end) | 342 Hz / 222 Hz / 221 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.768 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## title_appear.rise

Candidate. [title_appear.rise.wav](title_appear.rise.wav) · [title_appear.rise.png](title_appear.rise.png)

![title_appear.rise](title_appear.rise.png)

| Metric | Value |
| --- | --- |
| Length | 1450.0 ms (63945 frames at 44100 Hz, mono) |
| Peak | -1.4 dBFS |
| RMS | -13.0 dBFS |
| Loudness (A-weighted RMS, active part) | -20.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -20.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.6 dB |
| Attack (10 to 90% of peak) | 702.81 ms |
| Decay to -20 dB | 368.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 847 per second |
| Dominant frequency (start / middle / end) | 195 Hz (G3) / 253 Hz (B3) / 880 Hz (A5) |
| Spectral centroid (start / middle / end) | 214 Hz / 290 Hz / 542 Hz |
| Spectral rolloff 85% (start / middle / end) | 206 Hz / 269 Hz / 880 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.768 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## menu_hover.sine

Candidate. [menu_hover.sine.wav](menu_hover.sine.wav) · [menu_hover.sine.png](menu_hover.sine.png)

![menu_hover.sine](menu_hover.sine.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -22.6 dBFS |
| RMS | -33.5 dBFS |
| Loudness (A-weighted RMS, active part) | -32.5 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -32.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 10.8 dB |
| Attack (10 to 90% of peak) | 4.72 ms |
| Decay to -20 dB | 27.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3000 per second |
| Dominant frequency (start / middle / end) | 1500 Hz (F#6) / 1500 Hz (F#6) / 1500 Hz (F#6) |
| Spectral centroid (start / middle / end) | 1500 Hz / 1500 Hz / 1500 Hz |
| Spectral rolloff 85% (start / middle / end) | 1540 Hz / 1540 Hz / 1540 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.1 |
| File | candidate (no file) |

No warnings.

## menu_hover.air

Candidate. [menu_hover.air.wav](menu_hover.air.wav) · [menu_hover.air.png](menu_hover.air.png)

![menu_hover.air](menu_hover.air.png)

| Metric | Value |
| --- | --- |
| Length | 60.0 ms (2646 frames at 44100 Hz, mono) |
| Peak | -18.5 dBFS |
| RMS | -32.0 dBFS |
| Loudness (A-weighted RMS, active part) | -32.5 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -32.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.5 dB |
| Attack (10 to 90% of peak) | 21.88 ms |
| Decay to -20 dB | 30.1 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0014 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 9967 per second |
| Dominant frequency (start / middle / end) | 2030 Hz (B6) / 929 Hz (A#5) / 16 Hz (C0) |
| Spectral centroid (start / middle / end) | 3778 Hz / 3491 Hz / 2979 Hz |
| Spectral rolloff 85% (start / middle / end) | 6998 Hz / 6040 Hz / 5868 Hz |
| Spectral flatness (start / middle / end) | 0.235 / 0.223 / 0.189 |
| Energy above 12 kHz / below 60 Hz | 6.7% / 3.4% |
| Picture | 960 x 532 px, 0.073 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## menu_click.sine

Candidate. [menu_click.sine.wav](menu_click.sine.wav) · [menu_click.sine.png](menu_click.sine.png)

![menu_click.sine](menu_click.sine.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -16.1 dBFS |
| RMS | -29.5 dBFS |
| Loudness (A-weighted RMS, active part) | -29.9 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -29.9 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.4 dB |
| Attack (10 to 90% of peak) | 1.54 ms |
| Decay to -20 dB | 26.9 ms |
| Decay to -60 dB | 65.6 ms |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1629 per second |
| Dominant frequency (start / middle / end) | 695 Hz (F5) / 777 Hz (G5) / 869 Hz (A5) |
| Spectral centroid (start / middle / end) | 736 Hz / 795 Hz / 875 Hz |
| Spectral rolloff 85% (start / middle / end) | 732 Hz / 818 Hz / 904 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## menu_click.wood

Candidate. [menu_click.wood.wav](menu_click.wood.wav) · [menu_click.wood.png](menu_click.wood.png)

![menu_click.wood](menu_click.wood.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -10.7 dBFS |
| RMS | -24.2 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 0.59 ms |
| Decay to -20 dB | 30.7 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0008 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 714 per second |
| Dominant frequency (start / middle / end) | 318 Hz (D#4) / 295 Hz (D4) / 274 Hz (C#4) |
| Spectral centroid (start / middle / end) | 366 Hz / 302 Hz / 280 Hz |
| Spectral rolloff 85% (start / middle / end) | 345 Hz / 323 Hz / 301 Hz |
| Spectral flatness (start / middle / end) | 0.003 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.2% / 0.4% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## menu_click.soft

Candidate. [menu_click.soft.wav](menu_click.soft.wav) · [menu_click.soft.png](menu_click.soft.png)

![menu_click.soft](menu_click.soft.png)

| Metric | Value |
| --- | --- |
| Length | 75.0 ms (3308 frames at 44100 Hz, mono) |
| Peak | -14.4 dBFS |
| RMS | -27.6 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.2 dB |
| Attack (10 to 90% of peak) | 3.81 ms |
| Decay to -20 dB | 33.5 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1280 per second |
| Dominant frequency (start / middle / end) | 553 Hz (C#5) / 629 Hz (D#5) / 716 Hz (F5) |
| Spectral centroid (start / middle / end) | 562 Hz / 638 Hz / 725 Hz |
| Spectral rolloff 85% (start / middle / end) | 581 Hz / 657 Hz / 743 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.091 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## menu_back.sine

Candidate. [menu_back.sine.wav](menu_back.sine.wav) · [menu_back.sine.png](menu_back.sine.png)

![menu_back.sine](menu_back.sine.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -16.9 dBFS |
| RMS | -29.9 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.1 dB |
| Attack (10 to 90% of peak) | 1.90 ms |
| Decay to -20 dB | 27.1 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1286 per second |
| Dominant frequency (start / middle / end) | 754 Hz (F#5) / 664 Hz (E5) / 585 Hz (D5) |
| Spectral centroid (start / middle / end) | 757 Hz / 666 Hz / 587 Hz |
| Spectral rolloff 85% (start / middle / end) | 786 Hz / 700 Hz / 624 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## menu_back.wood

Candidate. [menu_back.wood.wav](menu_back.wood.wav) · [menu_back.wood.png](menu_back.wood.png)

![menu_back.wood](menu_back.wood.png)

| Metric | Value |
| --- | --- |
| Length | 70.0 ms (3087 frames at 44100 Hz, mono) |
| Peak | -8.0 dBFS |
| RMS | -22.4 dBFS |
| Loudness (A-weighted RMS, active part) | -29.9 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -29.9 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.4 dB |
| Attack (10 to 90% of peak) | 0.70 ms |
| Decay to -20 dB | 31.0 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0030 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 714 per second |
| Dominant frequency (start / middle / end) | 249 Hz (B3) / 225 Hz (A3) / 204 Hz (G#3) |
| Spectral centroid (start / middle / end) | 286 Hz / 231 Hz / 209 Hz |
| Spectral rolloff 85% (start / middle / end) | 280 Hz / 258 Hz / 237 Hz |
| Spectral flatness (start / middle / end) | 0.002 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 1.1% |
| Picture | 960 x 532 px, 0.085 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## menu_back.soft

Candidate. [menu_back.soft.wav](menu_back.soft.wav) · [menu_back.soft.png](menu_back.soft.png)

![menu_back.soft](menu_back.soft.png)

| Metric | Value |
| --- | --- |
| Length | 75.0 ms (3308 frames at 44100 Hz, mono) |
| Peak | -15.5 dBFS |
| RMS | -28.6 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.1 dB |
| Attack (10 to 90% of peak) | 3.56 ms |
| Decay to -20 dB | 34.8 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1120 per second |
| Dominant frequency (start / middle / end) | 655 Hz (E5) / 570 Hz (C#5) / 496 Hz (B4) |
| Spectral centroid (start / middle / end) | 669 Hz / 583 Hz / 508 Hz |
| Spectral rolloff 85% (start / middle / end) | 689 Hz / 603 Hz / 528 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.091 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## start_transition.sweep

Candidate. [start_transition.sweep.wav](start_transition.sweep.wav) · [start_transition.sweep.png](start_transition.sweep.png)

![start_transition.sweep](start_transition.sweep.png)

| Metric | Value |
| --- | --- |
| Length | 800.0 ms (35280 frames at 44100 Hz, mono) |
| Peak | -8.0 dBFS |
| RMS | -16.0 dBFS |
| Loudness (A-weighted RMS, active part) | -20.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -20.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 8.0 dB |
| Attack (10 to 90% of peak) | 468.91 ms |
| Decay to -20 dB | 179.4 ms |
| Decay to -60 dB | 199.4 ms |
| DC offset | +0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 820 per second |
| Dominant frequency (start / middle / end) | 243 Hz (B3) / 352 Hz (F4) / 577 Hz (D5) |
| Spectral centroid (start / middle / end) | 249 Hz / 359 Hz / 596 Hz |
| Spectral rolloff 85% (start / middle / end) | 253 Hz / 382 Hz / 646 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.976 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## start_transition.steps

Candidate. [start_transition.steps.wav](start_transition.steps.wav) · [start_transition.steps.png](start_transition.steps.png)

![start_transition.steps](start_transition.steps.png)

| Metric | Value |
| --- | --- |
| Length | 880.0 ms (38808 frames at 44100 Hz, mono) |
| Peak | -6.7 dBFS |
| RMS | -18.0 dBFS |
| Loudness (A-weighted RMS, active part) | -20.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -20.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 11.3 dB |
| Attack (10 to 90% of peak) | 285.87 ms |
| Decay to -20 dB | 489.3 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0001 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1341 per second |
| Dominant frequency (start / middle / end) | 440 Hz (A4) / 659 Hz (E5) / 880 Hz (A5) |
| Spectral centroid (start / middle / end) | 430 Hz / 779 Hz / 877 Hz |
| Spectral rolloff 85% (start / middle / end) | 447 Hz / 883 Hz / 883 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.001 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.073 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## start_transition.whoosh

Candidate. [start_transition.whoosh.wav](start_transition.whoosh.wav) · [start_transition.whoosh.png](start_transition.whoosh.png)

![start_transition.whoosh](start_transition.whoosh.png)

| Metric | Value |
| --- | --- |
| Length | 800.0 ms (35280 frames at 44100 Hz, mono) |
| Peak | -4.5 dBFS |
| RMS | -19.4 dBFS |
| Loudness (A-weighted RMS, active part) | -20.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -20.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.8 dB |
| Attack (10 to 90% of peak) | 432.95 ms |
| Decay to -20 dB | 258.5 ms |
| Decay to -60 dB | 291.2 ms |
| DC offset | -0.0012 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 12272 per second |
| Dominant frequency (start / middle / end) | 1243 Hz (D#6) / 396 Hz (G4) / 440 Hz (A4) |
| Spectral centroid (start / middle / end) | 4562 Hz / 4372 Hz / 4298 Hz |
| Spectral rolloff 85% (start / middle / end) | 9620 Hz / 9028 Hz / 8632 Hz |
| Spectral flatness (start / middle / end) | 0.303 / 0.292 / 0.275 |
| Energy above 12 kHz / below 60 Hz | 9.3% / 1.5% |
| Picture | 960 x 532 px, 0.976 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## slider_tick.sine

Candidate. [slider_tick.sine.wav](slider_tick.sine.wav) · [slider_tick.sine.png](slider_tick.sine.png)

![slider_tick.sine](slider_tick.sine.png)

| Metric | Value |
| --- | --- |
| Length | 20.0 ms (882 frames at 44100 Hz, mono) |
| Peak | -20.5 dBFS |
| RMS | -32.7 dBFS |
| Loudness (A-weighted RMS, active part) | -31.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -31.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.2 dB |
| Attack (10 to 90% of peak) | 0.79 ms |
| Decay to -20 dB | 9.0 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3600 per second |
| Dominant frequency (start / middle / end) | 1870 Hz (A#6) / 1810 Hz (A6) / 1751 Hz (A6) |
| Spectral centroid (start / middle / end) | 1872 Hz / 1811 Hz / 1753 Hz |
| Spectral rolloff 85% (start / middle / end) | 1981 Hz / 1916 Hz / 1863 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.024 ms per pixel, amplitude scale +-0.1 |
| File | candidate (no file) |

No warnings.

## slider_tick.tick

Candidate. [slider_tick.tick.wav](slider_tick.tick.wav) · [slider_tick.tick.png](slider_tick.tick.png)

![slider_tick.tick](slider_tick.tick.png)

| Metric | Value |
| --- | --- |
| Length | 20.0 ms (882 frames at 44100 Hz, mono) |
| Peak | -13.8 dBFS |
| RMS | -31.5 dBFS |
| Loudness (A-weighted RMS, active part) | -31.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -31.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 17.7 dB |
| Attack (10 to 90% of peak) | 1.09 ms |
| Decay to -20 dB | 4.8 ms |
| Decay to -60 dB | 15.6 ms |
| DC offset | -0.0049 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 13400 per second |
| Dominant frequency (start / middle / end) | 16 Hz (C0) / 2314 Hz (D7) / 3648 Hz (A#7) |
| Spectral centroid (start / middle / end) | 3462 Hz / 6873 Hz / 4401 Hz |
| Spectral rolloff 85% (start / middle / end) | 7160 Hz / 14503 Hz / 7171 Hz |
| Spectral flatness (start / middle / end) | 0.272 / 0.522 / 0.229 |
| Energy above 12 kHz / below 60 Hz | 9.0% / 8.4% |
| Picture | 960 x 532 px, 0.024 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## toggle_on.sine

Candidate. [toggle_on.sine.wav](toggle_on.sine.wav) · [toggle_on.sine.png](toggle_on.sine.png)

![toggle_on.sine](toggle_on.sine.png)

| Metric | Value |
| --- | --- |
| Length | 65.0 ms (2867 frames at 44100 Hz, mono) |
| Peak | -20.3 dBFS |
| RMS | -30.2 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 9.9 dB |
| Attack (10 to 90% of peak) | 1.70 ms |
| Decay to -20 dB | 57.4 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2215 per second |
| Dominant frequency (start / middle / end) | 880 Hz (A5) / 1319 Hz (E6) / 1319 Hz (E6) |
| Spectral centroid (start / middle / end) | 880 Hz / 1313 Hz / 1319 Hz |
| Spectral rolloff 85% (start / middle / end) | 904 Hz / 1367 Hz / 1346 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.079 ms per pixel, amplitude scale +-0.1 |
| File | candidate (no file) |

No warnings.

## toggle_on.knock

Candidate. [toggle_on.knock.wav](toggle_on.knock.wav) · [toggle_on.knock.png](toggle_on.knock.png)

![toggle_on.knock](toggle_on.knock.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -9.5 dBFS |
| RMS | -24.3 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.8 dB |
| Attack (10 to 90% of peak) | 0.77 ms |
| Decay to -20 dB | 24.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0012 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1040 per second |
| Dominant frequency (start / middle / end) | 316 Hz (D#4) / 351 Hz (F4) / 390 Hz (G4) |
| Spectral centroid (start / middle / end) | 412 Hz / 360 Hz / 397 Hz |
| Spectral rolloff 85% (start / middle / end) | 355 Hz / 388 Hz / 431 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.4% / 0.3% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## toggle_off.sine

Candidate. [toggle_off.sine.wav](toggle_off.sine.wav) · [toggle_off.sine.png](toggle_off.sine.png)

![toggle_off.sine](toggle_off.sine.png)

| Metric | Value |
| --- | --- |
| Length | 65.0 ms (2867 frames at 44100 Hz, mono) |
| Peak | -20.4 dBFS |
| RMS | -30.2 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 9.9 dB |
| Attack (10 to 90% of peak) | 1.84 ms |
| Decay to -20 dB | 57.2 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2184 per second |
| Dominant frequency (start / middle / end) | 1319 Hz (E6) / 880 Hz (A5) / 880 Hz (A5) |
| Spectral centroid (start / middle / end) | 1318 Hz / 886 Hz / 880 Hz |
| Spectral rolloff 85% (start / middle / end) | 1346 Hz / 937 Hz / 904 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.079 ms per pixel, amplitude scale +-0.1 |
| File | candidate (no file) |

No warnings.

## toggle_off.knock

Candidate. [toggle_off.knock.wav](toggle_off.knock.wav) · [toggle_off.knock.png](toggle_off.knock.png)

![toggle_off.knock](toggle_off.knock.png)

| Metric | Value |
| --- | --- |
| Length | 50.0 ms (2205 frames at 44100 Hz, mono) |
| Peak | -11.2 dBFS |
| RMS | -26.0 dBFS |
| Loudness (A-weighted RMS, active part) | -30.0 dBFS |
| Class target | ui_tick: -30 dB +-3, at most 80 ms |
| Loudness in context (default bus volume) | -30.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.7 dB |
| Attack (10 to 90% of peak) | 1.52 ms |
| Decay to -20 dB | 23.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0006 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 800 per second |
| Dominant frequency (start / middle / end) | 400 Hz (G4) / 360 Hz (F#4) / 324 Hz (E4) |
| Spectral centroid (start / middle / end) | 494 Hz / 370 Hz / 332 Hz |
| Spectral rolloff 85% (start / middle / end) | 441 Hz / 398 Hz / 366 Hz |
| Spectral flatness (start / middle / end) | 0.007 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.4% / 0.0% |
| Picture | 960 x 532 px, 0.061 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## clock_tick.relay

Candidate. [clock_tick.relay.wav](clock_tick.relay.wav) · [clock_tick.relay.png](clock_tick.relay.png)

![clock_tick.relay](clock_tick.relay.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -14.3 dBFS |
| RMS | -30.1 dBFS |
| Loudness (A-weighted RMS, active part) | -33.2 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -33.2 dBFS (bus gain 0.0 dB) |
| Crest factor | 15.8 dB |
| Attack (10 to 90% of peak) | 0.48 ms |
| Decay to -20 dB | 18.3 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1450 per second |
| Dominant frequency (start / middle / end) | 403 Hz (G4) / 361 Hz (F#4) / 325 Hz (E4) |
| Spectral centroid (start / middle / end) | 1105 Hz / 382 Hz / 338 Hz |
| Spectral rolloff 85% (start / middle / end) | 495 Hz / 420 Hz / 377 Hz |
| Spectral flatness (start / middle / end) | 0.052 / 0.001 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 3.6% / 0.1% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## clock_tick.clock

Candidate. [clock_tick.clock.wav](clock_tick.clock.wav) · [clock_tick.clock.png](clock_tick.clock.png)

![clock_tick.clock](clock_tick.clock.png)

| Metric | Value |
| --- | --- |
| Length | 35.0 ms (1544 frames at 44100 Hz, mono) |
| Peak | -13.1 dBFS |
| RMS | -27.6 dBFS |
| Loudness (A-weighted RMS, active part) | -24.3 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -24.3 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.4 dB |
| Attack (10 to 90% of peak) | 0.84 ms |
| Decay to -20 dB | 10.1 ms |
| Decay to -60 dB | 30.8 ms |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 3313 per second |
| Dominant frequency (start / middle / end) | 1858 Hz (A#6) / 1771 Hz (A6) / 1688 Hz (G#6) |
| Spectral centroid (start / middle / end) | 1867 Hz / 1773 Hz / 1690 Hz |
| Spectral rolloff 85% (start / middle / end) | 1949 Hz / 1863 Hz / 1776 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 0.0% |
| Picture | 960 x 532 px, 0.043 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

Warnings:

- too loud for circuit: -24.3 dB, target -32 dB (+-3)

## clock_tick.wood

Candidate. [clock_tick.wood.wav](clock_tick.wood.wav) · [clock_tick.wood.png](clock_tick.wood.png)

![clock_tick.wood](clock_tick.wood.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -12.9 dBFS |
| RMS | -27.7 dBFS |
| Loudness (A-weighted RMS, active part) | -27.7 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -27.7 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.8 dB |
| Attack (10 to 90% of peak) | 0.95 ms |
| Decay to -20 dB | 12.7 ms |
| Decay to -60 dB | 36.3 ms |
| DC offset | +0.0005 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1100 per second |
| Dominant frequency (start / middle / end) | 663 Hz (E5) / 591 Hz (D5) / 527 Hz (C5) |
| Spectral centroid (start / middle / end) | 705 Hz / 616 Hz / 548 Hz |
| Spectral rolloff 85% (start / middle / end) | 732 Hz / 668 Hz / 603 Hz |
| Spectral flatness (start / middle / end) | 0.002 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 0.1% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

Warnings:

- too loud for circuit: -27.7 dB, target -32 dB (+-3)

## clock_tock.relay

Candidate. [clock_tock.relay.wav](clock_tock.relay.wav) · [clock_tock.relay.png](clock_tock.relay.png)

![clock_tock.relay](clock_tock.relay.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -15.4 dBFS |
| RMS | -29.5 dBFS |
| Loudness (A-weighted RMS, active part) | -34.5 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -34.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.1 dB |
| Attack (10 to 90% of peak) | 0.59 ms |
| Decay to -20 dB | 21.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0002 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1100 per second |
| Dominant frequency (start / middle / end) | 325 Hz (E4) / 294 Hz (D4) / 266 Hz (C4) |
| Spectral centroid (start / middle / end) | 544 Hz / 306 Hz / 277 Hz |
| Spectral rolloff 85% (start / middle / end) | 388 Hz / 345 Hz / 323 Hz |
| Spectral flatness (start / middle / end) | 0.015 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 1.2% / 0.1% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## clock_tock.clock

Candidate. [clock_tock.clock.wav](clock_tock.clock.wav) · [clock_tock.clock.png](clock_tock.clock.png)

![clock_tock.clock](clock_tock.clock.png)

| Metric | Value |
| --- | --- |
| Length | 35.0 ms (1544 frames at 44100 Hz, mono) |
| Peak | -12.4 dBFS |
| RMS | -27.0 dBFS |
| Loudness (A-weighted RMS, active part) | -24.3 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -24.3 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.5 dB |
| Attack (10 to 90% of peak) | 0.66 ms |
| Decay to -20 dB | 11.1 ms |
| Decay to -60 dB | 32.2 ms |
| DC offset | +0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2742 per second |
| Dominant frequency (start / middle / end) | 1516 Hz (F#6) / 1445 Hz (F#6) / 1378 Hz (F6) |
| Spectral centroid (start / middle / end) | 1522 Hz / 1447 Hz / 1379 Hz |
| Spectral rolloff 85% (start / middle / end) | 1604 Hz / 1529 Hz / 1464 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.043 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

Warnings:

- too loud for circuit: -24.3 dB, target -32 dB (+-3)

## clock_tock.wood

Candidate. [clock_tock.wood.wav](clock_tock.wood.wav) · [clock_tock.wood.png](clock_tock.wood.png)

![clock_tock.wood](clock_tock.wood.png)

| Metric | Value |
| --- | --- |
| Length | 40.0 ms (1764 frames at 44100 Hz, mono) |
| Peak | -12.5 dBFS |
| RMS | -27.5 dBFS |
| Loudness (A-weighted RMS, active part) | -29.0 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -29.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 15.0 dB |
| Attack (10 to 90% of peak) | 1.09 ms |
| Decay to -20 dB | 13.8 ms |
| Decay to -60 dB | 37.1 ms |
| DC offset | +0.0004 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 950 per second |
| Dominant frequency (start / middle / end) | 530 Hz (C5) / 471 Hz (A#4) / 418 Hz (G#4) |
| Spectral centroid (start / middle / end) | 556 Hz / 489 Hz / 435 Hz |
| Spectral rolloff 85% (start / middle / end) | 592 Hz / 538 Hz / 484 Hz |
| Spectral flatness (start / middle / end) | 0.001 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.1% / 0.0% |
| Picture | 960 x 532 px, 0.049 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

Warnings:

- too loud for circuit: -29.0 dB, target -32 dB (+-3)

## relay_chatter.relay

Candidate. [relay_chatter.relay.wav](relay_chatter.relay.wav) · [relay_chatter.relay.png](relay_chatter.relay.png)

![relay_chatter.relay](relay_chatter.relay.png)

| Metric | Value |
| --- | --- |
| Length | 14.0 ms (617 frames at 44100 Hz, mono) |
| Peak | -19.6 dBFS |
| RMS | -31.9 dBFS |
| Loudness (A-weighted RMS, active part) | -33.5 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -33.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.3 dB |
| Attack (10 to 90% of peak) | 0.59 ms |
| Decay to -20 dB | 7.6 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0006 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2430 per second |
| Dominant frequency (start / middle / end) | 484 Hz (B4) / 448 Hz (A4) / 414 Hz (G#4) |
| Spectral centroid (start / middle / end) | 1424 Hz / 472 Hz / 426 Hz |
| Spectral rolloff 85% (start / middle / end) | 1561 Hz / 603 Hz / 571 Hz |
| Spectral flatness (start / middle / end) | 0.079 / 0.001 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 4.1% / 0.1% |
| Picture | 960 x 532 px, 0.017 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## relay_chatter.dry

Candidate. [relay_chatter.dry.wav](relay_chatter.dry.wav) · [relay_chatter.dry.png](relay_chatter.dry.png)

![relay_chatter.dry](relay_chatter.dry.png)

| Metric | Value |
| --- | --- |
| Length | 10.0 ms (441 frames at 44100 Hz, mono) |
| Peak | -17.3 dBFS |
| RMS | -34.3 dBFS |
| Loudness (A-weighted RMS, active part) | -30.5 dBFS |
| Class target | circuit: -32 dB +-3, at most 250 ms |
| Loudness in context (default bus volume) | -30.5 dBFS (bus gain 0.0 dB) |
| Crest factor | 17.1 dB |
| Attack (10 to 90% of peak) | 0.29 ms |
| Decay to -20 dB | 2.0 ms |
| Decay to -60 dB | 6.1 ms |
| DC offset | +0.0003 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 10400 per second |
| Dominant frequency (start / middle / end) | 1163 Hz (D6) / 1163 Hz (D6) / 1163 Hz (D6) |
| Spectral centroid (start / middle / end) | 6232 Hz / 6232 Hz / 6232 Hz |
| Spectral rolloff 85% (start / middle / end) | 11919 Hz / 11919 Hz / 11919 Hz |
| Spectral flatness (start / middle / end) | 0.404 / 0.404 / 0.404 |
| Energy above 12 kHz / below 60 Hz | 12.6% / 0.0% |
| Picture | 960 x 532 px, 0.012 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

Warnings:

- 13% of the energy is above 12 kHz (harsh, and lost on small speakers)

## check_pass.chime

Candidate. [check_pass.chime.wav](check_pass.chime.wav) · [check_pass.chime.png](check_pass.chime.png)

![check_pass.chime](check_pass.chime.png)

| Metric | Value |
| --- | --- |
| Length | 920.0 ms (40572 frames at 44100 Hz, mono) |
| Peak | -5.8 dBFS |
| RMS | -19.4 dBFS |
| Loudness (A-weighted RMS, active part) | -20.8 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -20.8 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.6 dB |
| Attack (10 to 90% of peak) | 230.29 ms |
| Decay to -20 dB | 353.4 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1474 per second |
| Dominant frequency (start / middle / end) | 659 Hz (E5) / 784 Hz (G5) / 784 Hz (G5) |
| Spectral centroid (start / middle / end) | 646 Hz / 752 Hz / 754 Hz |
| Spectral rolloff 85% (start / middle / end) | 662 Hz / 786 Hz / 786 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.122 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## check_pass.rise

Candidate. [check_pass.rise.wav](check_pass.rise.wav) · [check_pass.rise.png](check_pass.rise.png)

![check_pass.rise](check_pass.rise.png)

| Metric | Value |
| --- | --- |
| Length | 1100.0 ms (48510 frames at 44100 Hz, mono) |
| Peak | -8.0 dBFS |
| RMS | -21.7 dBFS |
| Loudness (A-weighted RMS, active part) | -22.0 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -22.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.8 dB |
| Attack (10 to 90% of peak) | 104.78 ms |
| Decay to -20 dB | 361.0 ms |
| Decay to -60 dB | 861.1 ms |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 2027 per second |
| Dominant frequency (start / middle / end) | 587 Hz (D5) / 1175 Hz (D6) / 1175 Hz (D6) |
| Spectral centroid (start / middle / end) | 582 Hz / 1110 Hz / 1094 Hz |
| Spectral rolloff 85% (start / middle / end) | 595 Hz / 1176 Hz / 1176 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.341 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## check_pass.fifth

Candidate. [check_pass.fifth.wav](check_pass.fifth.wav) · [check_pass.fifth.png](check_pass.fifth.png)

![check_pass.fifth](check_pass.fifth.png)

| Metric | Value |
| --- | --- |
| Length | 1040.0 ms (45864 frames at 44100 Hz, mono) |
| Peak | -6.0 dBFS |
| RMS | -20.5 dBFS |
| Loudness (A-weighted RMS, active part) | -21.7 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -21.7 dBFS (bus gain 0.0 dB) |
| Crest factor | 14.6 dB |
| Attack (10 to 90% of peak) | 7.48 ms |
| Decay to -20 dB | 429.6 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 1717 per second |
| Dominant frequency (start / middle / end) | 659 Hz (E5) / 880 Hz (A5) / 880 Hz (A5) |
| Spectral centroid (start / middle / end) | 727 Hz / 774 Hz / 771 Hz |
| Spectral rolloff 85% (start / middle / end) | 883 Hz / 880 Hz / 880 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 1.268 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## check_fail.settle

Candidate. [check_fail.settle.wav](check_fail.settle.wav) · [check_fail.settle.png](check_fail.settle.png)

![check_fail.settle](check_fail.settle.png)

| Metric | Value |
| --- | --- |
| Length | 570.0 ms (25137 frames at 44100 Hz, mono) |
| Peak | -4.9 dBFS |
| RMS | -17.4 dBFS |
| Loudness (A-weighted RMS, active part) | -22.6 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -22.6 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 129.98 ms |
| Decay to -20 dB | 210.8 ms |
| Decay to -60 dB | not reached |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 684 per second |
| Dominant frequency (start / middle / end) | 392 Hz (G4) / 330 Hz (E4) / 330 Hz (E4) |
| Spectral centroid (start / middle / end) | 379 Hz / 336 Hz / 332 Hz |
| Spectral rolloff 85% (start / middle / end) | 396 Hz / 334 Hz / 334 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.695 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

No warnings.

## check_fail.hum

Candidate. [check_fail.hum.wav](check_fail.hum.wav) · [check_fail.hum.png](check_fail.hum.png)

![check_fail.hum](check_fail.hum.png)

| Metric | Value |
| --- | --- |
| Length | 640.0 ms (28224 frames at 44100 Hz, mono) |
| Peak | -4.7 dBFS |
| RMS | -17.1 dBFS |
| Loudness (A-weighted RMS, active part) | -23.8 dBFS |
| Class target | reward: -20 dB +-3, at most 1500 ms |
| Loudness in context (default bus volume) | -23.8 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 151.66 ms |
| Decay to -20 dB | 266.8 ms |
| Decay to -60 dB | not reached |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 578 per second |
| Dominant frequency (start / middle / end) | 330 Hz (E4) / 277 Hz (C#4) / 277 Hz (C#4) |
| Spectral centroid (start / middle / end) | 321 Hz / 283 Hz / 279 Hz |
| Spectral rolloff 85% (start / middle / end) | 334 Hz / 283 Hz / 280 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 0.0% |
| Picture | 960 x 532 px, 0.780 ms per pixel, amplitude scale +-1 |
| File | candidate (no file) |

Warnings:

- too quiet for reward: -23.8 dB, target -20 dB (+-3)

## title_ambience.drone

Candidate. [title_ambience.drone.wav](title_ambience.drone.wav) · [title_ambience.drone.png](title_ambience.drone.png)

![title_ambience.drone](title_ambience.drone.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -13.8 dBFS |
| RMS | -27.1 dBFS |
| Loudness (A-weighted RMS, active part) | -38.0 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -38.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.2 dB |
| Attack (10 to 90% of peak) | 10073.06 ms |
| Decay to -20 dB | 9499.9 ms |
| Decay to -60 dB | 9674.2 ms |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 414 per second |
| Dominant frequency (start / middle / end) | 110 Hz (A2) / 110 Hz (A2) / 110 Hz (A2) |
| Spectral centroid (start / middle / end) | 166 Hz / 175 Hz / 179 Hz |
| Spectral rolloff 85% (start / middle / end) | 255 Hz / 273 Hz / 282 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 4.5% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## title_ambience.warm

Candidate. [title_ambience.warm.wav](title_ambience.warm.wav) · [title_ambience.warm.png](title_ambience.warm.png)

![title_ambience.warm](title_ambience.warm.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -13.2 dBFS |
| RMS | -25.6 dBFS |
| Loudness (A-weighted RMS, active part) | -37.6 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -37.6 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 1976.89 ms |
| Decay to -20 dB | 13727.6 ms |
| Decay to -60 dB | 13886.9 ms |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 364 per second |
| Dominant frequency (start / middle / end) | 110 Hz (A2) / 110 Hz (A2) / 110 Hz (A2) |
| Spectral centroid (start / middle / end) | 160 Hz / 160 Hz / 150 Hz |
| Spectral rolloff 85% (start / middle / end) | 240 Hz / 240 Hz / 222 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 5.7% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## title_ambience.air

Candidate. [title_ambience.air.wav](title_ambience.air.wav) · [title_ambience.air.png](title_ambience.air.png)

![title_ambience.air](title_ambience.air.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -15.8 dBFS |
| RMS | -29.6 dBFS |
| Loudness (A-weighted RMS, active part) | -37.9 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -37.9 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.9 dB |
| Attack (10 to 90% of peak) | 17245.76 ms |
| Decay to -20 dB | 767.5 ms |
| Decay to -60 dB | 980.0 ms |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 603 per second |
| Dominant frequency (start / middle / end) | 220 Hz (A3) / 220 Hz (A3) / 220 Hz (A3) |
| Spectral centroid (start / middle / end) | 247 Hz / 237 Hz / 233 Hz |
| Spectral rolloff 85% (start / middle / end) | 386 Hz / 365 Hz / 366 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 4.6% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## editor_room_tone.hvac

Candidate. [editor_room_tone.hvac.wav](editor_room_tone.hvac.wav) · [editor_room_tone.hvac.png](editor_room_tone.hvac.png)

![editor_room_tone.hvac](editor_room_tone.hvac.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -14.3 dBFS |
| RMS | -27.2 dBFS |
| Loudness (A-weighted RMS, active part) | -38.0 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -38.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.9 dB |
| Attack (10 to 90% of peak) | 850.68 ms |
| Decay to -20 dB | 8592.2 ms |
| Decay to -60 dB | 8770.5 ms |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 429 per second |
| Dominant frequency (start / middle / end) | 124 Hz (B2) / 137 Hz (C#3) / 84 Hz (E2) |
| Spectral centroid (start / middle / end) | 180 Hz / 175 Hz / 176 Hz |
| Spectral rolloff 85% (start / middle / end) | 277 Hz / 268 Hz / 263 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 5.6% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.2 |
| File | candidate (no file) |

No warnings.

## editor_room_tone.distant

Candidate. [editor_room_tone.distant.wav](editor_room_tone.distant.wav) · [editor_room_tone.distant.png](editor_room_tone.distant.png)

![editor_room_tone.distant](editor_room_tone.distant.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -13.1 dBFS |
| RMS | -25.5 dBFS |
| Loudness (A-weighted RMS, active part) | -38.0 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -38.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 12.4 dB |
| Attack (10 to 90% of peak) | 1275.85 ms |
| Decay to -20 dB | 18344.3 ms |
| Decay to -60 dB | 18540.6 ms |
| DC offset | +0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 348 per second |
| Dominant frequency (start / middle / end) | 97 Hz (G2) / 135 Hz (C#3) / 147 Hz (D3) |
| Spectral centroid (start / middle / end) | 142 Hz / 149 Hz / 159 Hz |
| Spectral rolloff 85% (start / middle / end) | 206 Hz / 221 Hz / 235 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 7.4% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.

## editor_room_tone.hum

Candidate. [editor_room_tone.hum.wav](editor_room_tone.hum.wav) · [editor_room_tone.hum.png](editor_room_tone.hum.png)

![editor_room_tone.hum](editor_room_tone.hum.png)

| Metric | Value |
| --- | --- |
| Length | 20000.0 ms (882000 frames at 44100 Hz, stereo) |
| Peak | -13.5 dBFS |
| RMS | -27.3 dBFS |
| Loudness (A-weighted RMS, active part) | -38.0 dBFS |
| Class target | ambient: -38 dB +-3, at most 30000 ms |
| Loudness in context (default bus volume) | -38.0 dBFS (bus gain 0.0 dB) |
| Crest factor | 13.8 dB |
| Attack (10 to 90% of peak) | 4941.04 ms |
| Decay to -20 dB | 12843.8 ms |
| Decay to -60 dB | 13053.9 ms |
| DC offset | -0.0000 |
| First / last sample | +0.0000 / +0.0000 |
| Clipped samples | 0 |
| Zero crossings | 421 per second |
| Dominant frequency (start / middle / end) | 110 Hz (A2) / 110 Hz (A2) / 110 Hz (A2) |
| Spectral centroid (start / middle / end) | 185 Hz / 183 Hz / 175 Hz |
| Spectral rolloff 85% (start / middle / end) | 274 Hz / 287 Hz / 265 Hz |
| Spectral flatness (start / middle / end) | 0.000 / 0.000 / 0.000 |
| Energy above 12 kHz / below 60 Hz | 0.0% / 4.7% |
| Picture | 960 x 532 px, 24.390 ms per pixel, amplitude scale +-0.5 |
| File | candidate (no file) |

No warnings.
