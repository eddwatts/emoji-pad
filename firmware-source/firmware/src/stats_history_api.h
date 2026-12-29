#pragma once
#include "stats_sd_log.h"
StatsSdLog& statsHistory();
bool statsRetention(uint32_t days);
bool statsBaseline(bool clear);
