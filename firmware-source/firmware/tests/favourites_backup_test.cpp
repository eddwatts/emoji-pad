// Native, no Arduino toolchain: g++ -std=c++17 -Idesktop_stubs -I../src ../src/favs.cpp favourites_backup_test.cpp -o /tmp/fav-test && /tmp/fav-test
#include <cassert>
#include <cstdint>
#include <cstdio>
#include "favs.h"
#include "builtin_emoji.h"
uint32_t simulatedMillis=1000;
const BuiltinEmoji BUILTIN_EMOJI[BUILTIN_COUNT] = {
  {{0x1F600},1},{{0x1F603},1},{{0x1F604},1},{{0x1F601},1}
};
int main() {
  Preferences prefs;
  favs::begin(&prefs);
  assert(!favs::snapshot().hasData);
  int kicked=-1;
  favs::recordUse(0,&kicked);
  favs::recordUse(1,&kicked);
  favs::recordUse(1,&kicked);
  auto orig=favs::snapshot();
  assert(orig.entries==2&&orig.taps==3);
  favs::Entry entries[9]={};
  assert(favs::exportEntries(0,entries,9)==2);
  assert(favs::restoreBegin(2,orig.taps,orig.checksum));
  assert(favs::restoreData(0,entries,2));
  assert(favs::restoreCommit());
  auto after=favs::snapshot();
  assert(after.checksum==orig.checksum&&after.taps==3&&after.entries==2);
  assert(!favs::restoreCommit());
  // A corrupt checksum must not alter valid NVS data.
  assert(favs::restoreBegin(2,3,orig.checksum^1));
  assert(favs::restoreData(0,entries,2));
  assert(!favs::restoreCommit());
  favs::restoreCancel();
  assert(favs::snapshot().checksum==orig.checksum);
  assert(!favs::restoreBegin(BUILTIN_COUNT+1,3,orig.checksum));
  // Out-of-order or missing chunks must be rejected.
  assert(favs::restoreBegin(2,3,orig.checksum));
  assert(!favs::restoreData(1,entries,1));
  assert(!favs::restoreCommit());
  favs::restoreCancel();
  puts("favourites backup/restore native tests passed");
}
