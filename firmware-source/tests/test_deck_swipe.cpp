#include "../firmware/src/deck_swipe.h"
#include <cassert>
#include <cstdio>
int main() {
  using deck_swipe::Gesture;
  Gesture g;
  g.begin(300,100,true); g.move(220,110); assert(g.consumed && g.release()==1);
  g.begin(100,100,true); g.move(185,96); assert(g.consumed && g.release()==-1);
  g.begin(300,100,true); g.move(245,100); assert(!g.consumed && g.release()==0);
  g.begin(300,100,true); g.move(200,200); assert(!g.consumed && g.release()==0);
  g.begin(300,100,false); g.move(100,100); assert(!g.consumed && g.release()==0);
  g.begin(300,100,true); g.move(210,100); g.move(298,100); assert(g.consumed && g.release()==0);
  g.begin(300,100,true); g.move(220,100); g.cancel(); assert(g.release()==0);
  std::puts("deck swipe gesture tests: PASS (7 cases)");
}
