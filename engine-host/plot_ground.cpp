#include <algorithm>
#include <string>

#include "plot_limits.hpp"
#include "plot_receiver.hpp"
#include "protocol.hpp"

// Ground track plots (GMAT GroundTrack resource): one point per update, with
// longitude and latitude per satellite.

bool HostPlotReceiver::CreateGroundTrackWindow(const std::string& name,
                                               const std::string& old_name,
                                               const std::string&, Real, Real, Real, Real,
                                               bool)
{
   renamed_plot(name, old_name, "ground-track");
   return true;
}

void HostPlotReceiver::SetGroundTrackOption(const std::string&, const std::string&,
                                            const std::string&)
{
}

bool HostPlotReceiver::UpdateGroundTrackData(const std::string& name, double epoch,
                                             const double* longlat, int satcount)
{
   // GMAT passes 2 values per satellite (longitude, latitude), in satellite order.
   if (satcount <= 0)
      return true;
   Plot& item = plot(name, "ground-track");
   if (longlat == nullptr) {
      ++item.dropped;
      return false;
   }
   const std::size_t count = static_cast<std::size_t>(satcount);
   const std::size_t kept = std::min(count, kMaxSatellites);
   if (!item.opened)
      item.satellites = count;
   item.dropped_detail += count - kept;
   std::string satellites;
   for (std::size_t index = 0; index < kept; ++index) {
      if (index != 0)
         satellites += ',';
      satellites += "{\"object_index\":" + std::to_string(index) +
                    ",\"longitude_deg\":" + number(longlat[2 * index]) +
                    ",\"latitude_deg\":" + number(longlat[2 * index + 1]) + "}";
   }
   const std::string point = "{\"epoch\":" + number(epoch) +
                             ",\"satellites\":[" + satellites + "]," +
                             "\"satellites_truncated\":" +
                             (count > kept ? "true" : "false") + "}";
   return append(item, point);
}

bool HostPlotReceiver::TakeGroundTrackAction(const std::string& name,
                                             const std::string& action)
{
   // Only the actions that move data are handled. Map settings such as UseGrid and
   // AddStation are not sent.
   if (action != "RunComplete" && action != "Refresh")
      return true;
   auto item = plots_.find(name);
   return item == plots_.end() || flush(item->second);
}
