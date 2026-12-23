#include <cmath>
#include <cstdlib>
#include <string>

#include "RgbColor.hpp"
#include "plot_limits.hpp"
#include "plot_receiver.hpp"
#include "protocol.hpp"

// Data display plots (GMAT DynamicDataDisplay resource): one full grid snapshot per update.

std::string HostPlotReceiver::color(UnsignedInt color_value)
{
   RgbColor rgb(color_value);
   return "[" + std::to_string(static_cast<int>(rgb.Red())) + "," +
          std::to_string(static_cast<int>(rgb.Green())) + "," +
          std::to_string(static_cast<int>(rgb.Blue())) + "]";
}

std::string HostPlotReceiver::cell(std::size_t row, std::size_t col, const DDD& item,
                                   bool& text_truncated)
{
   // The reading is the whole value text when it parses as a finite number, else null.
   const std::string& text = item.paramValue;
   char* end = nullptr;
   const double parsed = std::strtod(text.c_str(), &end);
   const bool is_number = !text.empty() && end == text.c_str() + text.size() &&
                          std::isfinite(parsed);
   bool label_cut = false;
   bool value_cut = false;
   const std::string label = bounded_text(item.paramName, label_cut);
   const std::string shown = bounded_text(text, value_cut);
   if (label_cut || value_cut)
      text_truncated = true;
   return "{\"row\":" + std::to_string(row) + ",\"col\":" + std::to_string(col) + "," +
          json_value("label", label) + "," + json_value("value", shown) +
          ",\"reading\":" + (is_number ? number(parsed) : std::string("null")) +
          ",\"warn_limits\":[" + number(item.warnLowerBound) + "," +
          number(item.warnUpperBound) + "]" +
          ",\"crit_limits\":[" + number(item.critLowerBound) + "," +
          number(item.critUpperBound) + "]" +
          ",\"text_color\":" + color(item.paramTextColor) +
          ",\"background_color\":" + color(item.paramBackgroundColor) + "}";
}

bool HostPlotReceiver::CreateDynamicDataDisplay(const std::string& name,
                                                const std::string& old_name,
                                                const std::string&, Real, Real, Real, Real)
{
   renamed_plot(name, old_name, "data-display");
   return true;
}

bool HostPlotReceiver::SetDynamicDataTableSize(const std::string& name, Integer max_rows,
                                               Integer max_cols)
{
   Plot& item = plot(name, "data-display");
   item.max_rows = std::min(max_rows < 0 ? std::size_t{0} : static_cast<std::size_t>(max_rows),
                            kMaxDisplayRows);
   item.max_cols = std::min(max_cols < 0 ? std::size_t{0} : static_cast<std::size_t>(max_cols),
                            kMaxDisplayCols);
   return true;
}

bool HostPlotReceiver::UpdateDynamicDataDisplay(const std::string& name,
                                                std::vector<std::vector<DDD>> data)
{
   // Each call is a full snapshot of the grid. An empty name means an unused cell.
   Plot& item = plot(name, "data-display");
   std::string cells;
   std::size_t sent = 0;
   std::size_t dropped = 0;
   bool text_truncated = false;
   for (std::size_t row = 0; row < data.size(); ++row) {
      for (std::size_t col = 0; col < data[row].size(); ++col) {
         const DDD& entry = data[row][col];
         if (entry.paramName.empty())
            continue;
         if (row >= kMaxDisplayRows || col >= kMaxDisplayCols || sent >= kMaxDisplayCells) {
            ++dropped;
            continue;
         }
         if (sent != 0)
            cells += ',';
         cells += cell(row, col, entry, text_truncated);
         ++sent;
      }
   }
   item.dropped_detail += dropped;
   const std::string point = "{\"cells\":[" + cells + "],\"cells_truncated\":" +
                             (dropped > 0 ? "true" : "false") +
                             ",\"text_truncated\":" +
                             (text_truncated ? "true" : "false") + "}";
   return append(item, point);
}

bool HostPlotReceiver::DeleteDynamicData(const std::string&, const std::string&)
{
   return true;
}

bool HostPlotReceiver::SetDynamicDataTextColor(const std::string&,
                                               std::vector<std::vector<DDD>>)
{
   return true;
}
