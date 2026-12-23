#pragma once
#include <stdint.h>

// Pure gesture detector for the Stream Deck canvas (not the emoji catalogue).
// No LVGL/Arduino dependency, so the acceptance criteria can be host-tested.
namespace deck_swipe {
constexpr int MIN_HORIZONTAL_PX = 65;
constexpr int HORIZONTAL_OVER_VERTICAL = 3; // 1.5x using integer arithmetic
// An intentional swipe must travel 65px horizontally, with horizontal
// movement at least 1.5 times vertical movement.
struct Gesture {
  int16_t startX = 0, startY = 0;
  int16_t lastX = 0, lastY = 0;
  bool candidate = false;
  bool consumed = false;

  void begin(int x, int y, bool allowed) {
    startX = lastX = (int16_t)x;
    startY = lastY = (int16_t)y;
    candidate = allowed;
    consumed = false;
  }
  void move(int x, int y) {
    lastX = (int16_t)x;
    lastY = (int16_t)y;
    if (!candidate) return;
    int dx = x - startX, dy = y - startY;
    if (dx < 0) dx = -dx;
    if (dy < 0) dy = -dy;
    if (dx >= MIN_HORIZONTAL_PX && dx * 2 >= dy * HORIZONTAL_OVER_VERTICAL)
      consumed = true;
  }
  // -1 = finger moved right, previous deck; +1 = left, next deck.
  // Crossing the threshold once consumes the button tap, even if finger
  // returns to its start before release. Only a final horizontal swipe navigates.
  int release() {
    const int dx = lastX - startX, dy = lastY - startY;
    const int ax = dx < 0 ? -dx : dx;
    const int ay = dy < 0 ? -dy : dy;
    int direction = candidate && consumed && ax >= MIN_HORIZONTAL_PX &&
                    ax * 2 >= ay * HORIZONTAL_OVER_VERTICAL ? (dx < 0 ? 1 : -1) : 0;
    candidate = false;
    return direction;
  }
  void cancel() { candidate = false; consumed = false; }
};
}
