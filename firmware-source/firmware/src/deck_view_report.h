#pragma once
#include <stdint.h>

namespace deck_view_report {
inline uint8_t visiblePage(bool deckMode, bool statusOpen, bool backlightOn,
                           int tab, bool loaded, uint8_t selected) {
  return deckMode && !statusOpen && backlightOn && tab >= 2 && loaded ? selected : 0;
}
class Reporter {
  bool sent = false, throttled = false;
  uint8_t last = 0;
  uint32_t retryAt = 0;
public:
  void reset() { sent = false; throttled = false; }
  template<class Send>
  void poll(bool online, uint8_t page, uint32_t now, Send send) {
    if (!online) { reset(); return; }
    if (sent && last == page) return;
    if (throttled && int32_t(now - retryAt) < 0) return;
    if (send(page)) { sent = true; last = page; throttled = false; }
    else { throttled = true; retryAt = now + 50; }
  }
};
}
