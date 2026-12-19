/* A short tune on the loudspeaker: the first phrase of "Ode to Joy", eight
 * notes of 110 ms with 20 ms between them, about a second in all. The
 * notes are drawn as bars on the screen and the tune ends with a final
 * LEDS value, so the root circuit's stored test can run it to its end.
 * Open the chip `speaker_port` to see the square wave made. */
#include "gq.h"

static const uint16_t NOTE_HZ[8] = {659, 659, 698, 784, 784, 698, 659, 587};
enum { NOTE_MS = 110, REST_MS = 20 };

int main(void) {
  silence();
  term_clear();
  term_puts("Ode to Joy\n");
  for (int i = 0; i < 8; i++) {
    rect(8 + i * 14, 100 - (NOTE_HZ[i] - 500) / 3, 10, 6, YELLOW);
    tone(NOTE_HZ[i], NOTE_MS);
    sleep_ms(REST_MS);
  }
  LEDS = 8;
  return 0;
}
