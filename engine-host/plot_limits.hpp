#ifndef GMAT_REBUILD_ENGINE_HOST_PLOT_LIMITS_HPP
#define GMAT_REBUILD_ENGINE_HOST_PLOT_LIMITS_HPP

#include <cstddef>
#include <string>

#include "protocol.hpp"

// Caps and helpers shared by the plot receiver and its ground track and data display parts.
// Ground track: satellites sent per point. Data display: rows, columns and cells per snapshot.
constexpr std::size_t kMaxSatellites = 256;
constexpr std::size_t kMaxDisplayRows = 256;
constexpr std::size_t kMaxDisplayCols = 64;
constexpr std::size_t kMaxDisplayCells = 1024;
// Bytes kept for each name, label and value. Solver progress uses the same limit.
constexpr std::size_t kMaxTextLength = 256;

inline std::string json_value(const std::string& key, const std::string& value)
{
   return json_string(key, value);
}

// Cuts text to kMaxTextLength bytes without splitting a UTF-8 character.
inline std::string bounded_text(const std::string& text, bool& truncated)
{
   if (text.size() <= kMaxTextLength)
      return text;
   truncated = true;
   std::size_t length = kMaxTextLength;
   while (length > 0 && (static_cast<unsigned char>(text[length]) & 0xc0) == 0x80)
      --length;
   return text.substr(0, length);
}

#endif
