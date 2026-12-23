#ifndef GMAT_REBUILD_ENGINE_HOST_PLOT_RECEIVER_REFERENCE_HPP
#define GMAT_REBUILD_ENGINE_HOST_PLOT_RECEIVER_REFERENCE_HPP

#include <cmath>

#include "CelestialBody.hpp"
#include "CoordinateConverter.hpp"
#include "Rmatrix33.hpp"
#include "SolarSystem.hpp"

// GMAT's canvas samples body positions and ecliptic rotation at every plot update.
inline std::string HostPlotReceiver::orbit_reference(Plot& item, Real time)
{
   if ((!item.view.sun_line && !item.view.ecliptic_plane) || item.solar == nullptr ||
       item.internal_cs == nullptr || item.view_cs == nullptr || !std::isfinite(time))
      return "";
   auto* earth = item.solar->GetBody("Earth");
   if (earth == nullptr)
      return "";
   CoordinateConverter converter;
   std::string fields;
   if (item.view.sun_line) {
      auto* sun = item.solar->GetBody("Sun");
      if (sun != nullptr) {
         Rvector6 state = sun->GetMJ2000State(time);
         Rvector6 in_view;
         if (converter.Convert(time, state, item.internal_cs, in_view, item.view_cs) &&
             std::isfinite(in_view[0]) && std::isfinite(in_view[1]) &&
             std::isfinite(in_view[2])) {
            const double value[3] = {in_view[0], in_view[1], in_view[2]};
            fields = "\"sun\":" + view_triple(value);
         }
      }
   }
   if (item.view.ecliptic_plane) {
      if (!item.ecliptic_cs)
         item.ecliptic_cs.reset(CoordinateSystem::CreateLocalCoordinateSystem(
            "EarthMJ2000Ec", "MJ2000Ec", earth, nullptr, nullptr, earth, item.solar));
      if (item.ecliptic_cs) {
         Rvector6 zero(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
         Rvector6 in_view;
         if (converter.Convert(time, zero, item.ecliptic_cs.get(), in_view, item.view_cs)) {
            const Rmatrix33 rotation = converter.GetLastRotationMatrix();
            const double normal[3] = {rotation.GetElement(0, 2),
                                      rotation.GetElement(1, 2),
                                      rotation.GetElement(2, 2)};
            if (std::isfinite(normal[0]) && std::isfinite(normal[1]) &&
                std::isfinite(normal[2])) {
               if (!fields.empty()) fields += ',';
               fields += "\"ecliptic_normal\":" + view_triple(normal);
            }
         }
      }
   }
   return fields.empty() ? "" : ",\"reference\":{" + fields + "}";
}

#endif
