"""Integration source guards; physical ESP32/Windows builds remain required."""
from pathlib import Path
import tomllib
root=Path(__file__).resolve().parents[1]
def read(p):return (root/p).read_text()
fw='firmware-source/firmware/src/'
m=read(fw+'main.cpp')
h=read(fw+'pad_telemetry_hid.h')
d=read(fw+'status_dashboard.h')
g=read(fw+'history_graph.h')
sd=read(fw+'stats_sd_log.h')
assert "dst[8]='X';dst[9]=1" in h and '0x21' in read(fw+'telemetry_protocol.h')
assert 'xQueueOverwrite' in h and 'SD.' not in h and 'lv_' not in h
assert 'const int positions[]={0,1,3,4,2,5};' in d
assert 'tapTargets_[i]={this,static_cast<uint8_t>(i)}' in d
assert 'tapTargets_[6+i]' in d and 'shownCableMask' in d
assert 'statusGraph.build(statusRoot)' in m and 'statusGraph.hide()' in m
assert 'statusHistory.record(statusSample,now)' in m and 'statusLog.record' in m
assert 'if(statusOpen&&live)' in m and m.index('statusHistory.record') < m.index('if(statusOpen&&live)')
assert 'cdc_assets::claimed()||!sd_asset_cache::idleForStats()' in m
assert 'statsResetIncludesSd=statusLog.canReset()' in m and 'if(statsResetIncludesSd)statusLog.requestReset()' in m
assert 'rangeMs_=RANGES[0]' in g and '43200000u' in g
assert '/emojipad-stats-v1' in sd and 'SD.begin' not in sd and 'SD.end' not in sd
assert 'SD.format' not in sd and 'SD.rmdir' not in sd and 'known_[scan_]' in sd
assert '10.17.3' in read('firmware-source/firmware/include/firmware_build.h')
assert tomllib.loads(read('sensor-service/Cargo.toml'))['package']['version']=='0.3.8'
assert '0.11.11' in read('installer/EmojiPadRust.iss') and 'stats-units-v01111.txt' in read('Build-Installer.ps1')
assert 'prefs.putUChar("statsUnit",uint8_t(next))' in m and 'prefs.getUChar("statsUnit",0)' in m
assert 'statusDashboard.setUnit(statusUnit)' in m and 'statusGraph.setUnit(statusUnit)' in m
assert 'displayTenths' in d and 'displayTenths' in g
assert 'shownCableMask' in d and 'lv_obj_add_flag(cableButtons_[i],LV_OBJ_FLAG_HIDDEN)' in d
assert 'then)<5000u' in read(fw+'extra_telemetry.h')
assert 'then)<5000u' in read('pcstats-firmware/src/extra_telemetry.h')
assert 't.elapsed()<Duration::from_secs(5)' in read('sensor-service/src/runtime.rs')
assert 'displayTenths' not in read(fw+'stats_log_format.h')
assert 'pcstats_ext::applyCables(latest,lastCables,seenCables,now)' in read('pcstats-firmware/src/main.cpp')
print('Stats history, units and cable freshness integration source checks passed.')
