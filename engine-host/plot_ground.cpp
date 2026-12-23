#include <algorithm>
#include <string>
#include <vector>

#include "Moderator.hpp"
#include "Subscriber.hpp"
#include "plot_limits.hpp"
#include "plot_receiver.hpp"
#include "protocol.hpp"

// Ground track plots (GMAT GroundTrack resource): one point per update, with
// longitude and latitude per satellite.

namespace {

// GMAT does not send the central body to the plot receiver. The GroundTrack subscriber
// keeps it as its CentralBody parameter, so read it from the configured subscriber that
// has the plot's name. Empty when there is no such GroundTrack.
std::string ground_track_body(const std::string& name)
{
   Subscriber* subscriber = Moderator::Instance()->GetSubscriber(name);
   if (subscriber == nullptr || !subscriber->IsOfType("GroundTrack"))
      return "";
   return subscriber->GetStringParameter("CentralBody");
}

}

bool HostPlotReceiver::CreateGroundTrackWindow(const std::string& name,
                                               const std::string& old_name,
                                               const std::string&, Real, Real, Real, Real,
                                               bool)
{
   Plot& item = renamed_plot(name, old_name, "ground-track");
   item.objects.clear();
   item.central_body = ground_track_body(name);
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
   constexpr const char* satellites_prefix = "Satellites=";
   if (action.rfind(satellites_prefix, 0) == 0) {
      Plot& item = plot(name, "ground-track");
      item.objects.clear();
      const std::string names =
         action.substr(std::char_traits<char>::length(satellites_prefix));
      if (!names.empty()) {
         std::size_t start = 0;
         while (start <= names.size() && item.objects.size() < kMaxSatellites) {
            const std::size_t separator = names.find('|', start);
            const std::size_t end = separator == std::string::npos ? names.size() : separator;
            bool truncated = false;
            item.objects.push_back(bounded_text(names.substr(start, end - start), truncated));
            if (separator == std::string::npos)
               break;
            start = separator + 1;
         }
      }
      return true;
   }
   // Only the actions that move data are handled. Map settings such as UseGrid and
   // AddStation are not sent.
   if (action != "RunComplete" && action != "Refresh")
      return true;
   auto item = plots_.find(name);
   return item == plots_.end() || flush(item->second);
}
