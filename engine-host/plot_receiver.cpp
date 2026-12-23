#include "plot_receiver.hpp"
#include "plot_receiver_reference.hpp"

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <iomanip>
#include <limits>
#include <sstream>

#include "CoordinateSystem.hpp"
#include "SpacePoint.hpp"
#include "plot_limits.hpp"
#include "protocol.hpp"

namespace {

constexpr std::size_t kBatchSize = 32;

}

HostPlotReceiver::HostPlotReceiver(FrameSink sink) : sink_(std::move(sink))
{
}

HostPlotReceiver::Plot& HostPlotReceiver::plot(const std::string& name,
                                                const std::string& kind)
{
   Plot& result = plots_[name];
   result.name = name;
   result.kind = kind;
   return result;
}

HostPlotReceiver::Plot& HostPlotReceiver::renamed_plot(const std::string& name,
                                                        const std::string& old_name,
                                                        const std::string& kind)
{
   if (name != old_name && !old_name.empty()) {
      auto old = plots_.find(old_name);
      if (old != plots_.end() && plots_.find(name) == plots_.end()) {
         old->second.name = name;
         plots_[name] = std::move(old->second);
         plots_.erase(old);
      }
   }
   Plot& result = plot(name, kind);
   result.kind = kind;
   return result;
}

bool HostPlotReceiver::send(FrameType type, const std::string& payload, std::size_t points)
{
   return sink_ && sink_(type, payload, points);
}

bool HostPlotReceiver::open(Plot& item)
{
   if (item.opened)
      return true;
   if (item.transport_failed)
      return false;

   std::string payload;
   if (item.kind == "ground-track") {
      const std::vector<std::string> names = item.objects.size() == item.satellites
                                                ? item.objects
                                                : std::vector<std::string>{};
      payload = "{" + json_value("name", item.name) + "," +
                json_value("kind", item.kind) + ",\"satellites\":" +
                std::to_string(item.satellites) + ",\"objects\":" +
                strings(names) + central_body_field(item.kind, item.central_body) + "}";
   } else if (item.kind == "data-display") {
      payload = "{" + json_value("name", item.name) + "," +
                json_value("kind", item.kind) + ",\"max_rows\":" +
                std::to_string(item.max_rows) + ",\"max_cols\":" +
                std::to_string(item.max_cols) + "}";
   } else {
      payload = "{" + json_value("name", item.name) + "," +
                json_value("kind", item.kind) + "," +
                "\"curves\":" + strings(item.curves) + "," +
                "\"objects\":" + strings(item.objects) + "," +
                json_value("x_axis", item.x_axis) + "," +
                json_value("y_axis", item.y_axis) +
                central_body_field(item.kind, item.central_body) +
                view_field(item.kind, item.view) + "}";
   }
   item.opened = send(FrameType::PlotOpen, payload);
   item.transport_failed = !item.opened;
   return item.opened;
}

bool HostPlotReceiver::flush(Plot& item)
{
   if (item.batch.empty())
      return !item.transport_failed;
   if (!open(item)) {
      item.dropped += item.batch.size();
      item.batch.clear();
      return false;
   }

   std::string payload = "{" + json_value("name", item.name) + "," +
                         json_value("kind", item.kind) + ",\"points\":[";
   for (std::size_t index = 0; index < item.batch.size(); ++index) {
      if (index != 0)
         payload += ',';
      payload += item.batch[index];
   }
   payload += "]}";

   const std::size_t count = item.batch.size();
   item.batch.clear();
   if (!send(FrameType::PlotPoints, payload, count)) {
      item.dropped += count;
      item.transport_failed = true;
      return false;
   }
   item.sent_points += count;
   return true;
}

void HostPlotReceiver::finish(Plot& item)
{
   if (item.ended)
      return;
   flush(item);
   if (item.opened && !item.transport_failed) {
      std::string payload = "{" + json_value("name", item.name) + "," +
                            json_value("kind", item.kind) +
                            ",\"dropped_points\":" +
                            std::to_string(item.dropped);
      if (item.kind == "ground-track")
         payload += ",\"dropped_satellites\":" + std::to_string(item.dropped_detail);
      else if (item.kind == "data-display")
         payload += ",\"dropped_cells\":" + std::to_string(item.dropped_detail);
      payload += "}";
      send(FrameType::PlotEnd, payload);
   }
   item.ended = true;
}

bool HostPlotReceiver::append(Plot& item, const std::string& point)
{
   if (item.ended || item.transport_failed) {
      ++item.dropped;
      return false;
   }
   item.batch.push_back(point);
   // A data display snapshot is large, so each one goes out in its own frame.
   const std::size_t limit = item.kind == "data-display" ? std::size_t{1} : kBatchSize;
   if (item.batch.size() >= limit)
      return flush(item);
   return true;
}

std::string HostPlotReceiver::number(double value)
{
   if (!std::isfinite(value))
      return "null";
   std::ostringstream result;
   result << std::setprecision(std::numeric_limits<double>::max_digits10) << value;
   return result.str();
}

std::string HostPlotReceiver::strings(const std::vector<std::string>& values)
{
   std::string result = "[";
   for (std::size_t index = 0; index < values.size(); ++index) {
      if (index != 0)
         result += ',';
      result += json_quote(values[index]);
   }
   result += ']';
   return result;
}

std::string HostPlotReceiver::values(const Rvector& vector)
{
   std::string result = "[";
   for (Integer index = 0; index < vector.GetSize(); ++index) {
      if (index != 0)
         result += ',';
      result += number(vector(index));
   }
   result += ']';
   return result;
}

bool HostPlotReceiver::CreateGlPlotWindow(const std::string& name,
                                          const std::string& old_name, Real, Real,
                                          Real, Real, bool, Integer)
{
   renamed_plot(name, old_name, "orbit-view");
   return true;
}

void HostPlotReceiver::SetGlSolarSystem(const std::string& name, SolarSystem* solar)
{
   plot(name, "orbit-view").solar = solar;
}

void HostPlotReceiver::SetGlObject(const std::string& name, const StringArray& names,
                                   const std::vector<SpacePoint*>&)
{
   plot(name, "orbit-view").objects = names;
}

void HostPlotReceiver::SetGlCoordSystem(const std::string& name, CoordinateSystem* internal,
                                        CoordinateSystem* view, CoordinateSystem*)
{
   // The points are sent in the view coordinate system, so its origin is the body they
   // are centred on. Set on every call, so a rerun cannot keep an older body.
   Plot& item = plot(name, "orbit-view");
   item.central_body = celestial_body_name(view);
   item.internal_cs = internal;
   item.view_cs = view;
   item.ecliptic_cs.reset();
}

void HostPlotReceiver::SetGl2dDrawingOption(const std::string&, const std::string&,
                                            const std::string&, Integer)
{
}

// GMAT's argument order: showLabels, drawEcPlane, drawXyPlane, drawWireFrame, drawAxes,
// drawGrid, drawSunLine, overlapPlot, usevpInfo, drawStars, drawConstellations, starCount.
void HostPlotReceiver::SetGl3dDrawingOption(const std::string& name, bool, bool ecliptic,
                                            bool xy, bool, bool axes, bool grid, bool sun,
                                            bool, bool initial, bool, bool, Integer)
{
   plot(name, "orbit-view").view.set_switches(axes, xy, ecliptic, grid, sun, initial);
}

void HostPlotReceiver::SetGl3dViewOption(const std::string& name, SpacePoint* point_ref,
                                         SpacePoint* point, SpacePoint* direction, Real scale,
                                         const Rvector3& ref_vec, const Rvector3& point_vec,
                                         const Rvector3& dir_vec, const std::string& up_axis,
                                         bool use_ref_vec, bool use_point_vec, bool use_dir_vec)
{
   Plot& item = plot(name, "orbit-view");
   set_camera(item.view, item.central_body, ViewReference{point_ref, use_ref_vec, ref_vec},
              ViewReference{point, use_point_vec, point_vec},
              ViewReference{direction, use_dir_vec, dir_vec}, scale, up_axis);
}

void HostPlotReceiver::SetGlDrawOrbitFlag(const std::string&, const std::vector<bool>&)
{
}

void HostPlotReceiver::SetGlShowObjectFlag(const std::string&, const std::vector<bool>&)
{
}

void HostPlotReceiver::SetGlUpdateFrequency(const std::string&, Integer)
{
}

bool HostPlotReceiver::IsThere(const std::string& name)
{
   return plots_.find(name) != plots_.end();
}

bool HostPlotReceiver::InitializeGlPlot(const std::string& name)
{
   return open(plot(name, "orbit-view"));
}

bool HostPlotReceiver::RefreshGlPlot(const std::string& name)
{
   auto item = plots_.find(name);
   return item == plots_.end() || flush(item->second);
}

bool HostPlotReceiver::DeleteGlPlot(const std::string& name)
{
   auto item = plots_.find(name);
   if (item == plots_.end())
      return true;
   finish(item->second);
   deleted_dropped_ += item->second.dropped;
   plots_.erase(item);
   return true;
}

bool HostPlotReceiver::SetGlEndOfRun(const std::string& name)
{
   finish(plot(name, "orbit-view"));
   return true;
}

bool HostPlotReceiver::UpdateGlPlot(const std::string& name, const std::string& old_name,
                                    const StringArray& names, const Real& time,
                                    const RealArray& pos_x, const RealArray& pos_y,
                                    const RealArray& pos_z, const RealArray& vel_x,
                                    const RealArray& vel_y, const RealArray& vel_z,
                                    const ColorMap&, const ColorMap&, bool, Integer, bool,
                                    bool, bool)
{
   Plot& item = renamed_plot(name, old_name, "orbit-view");
   if (!names.empty())
      item.objects = names;
   const std::size_t count = std::min({names.size(), pos_x.size(), pos_y.size(), pos_z.size(),
                                       vel_x.size(), vel_y.size(), vel_z.size()});
   const std::string reference = count > 0 ? orbit_reference(item, time) : "";
   bool result = true;
   for (std::size_t index = 0; index < count; ++index) {
      const std::string point = "{" + json_value("object", names[index]) +
                                ",\"epoch\":" + number(time) +
                                ",\"position\":[" + number(pos_x[index]) + "," +
                                number(pos_y[index]) + "," + number(pos_z[index]) +
                                "],\"velocity\":[" + number(vel_x[index]) + "," +
                                number(vel_y[index]) + "," + number(vel_z[index]) + "]" +
                                (index == 0 ? reference : "") + "}";
      result = append(item, point) && result;
   }
   return result;
}

bool HostPlotReceiver::TakeGlAction(const std::string&, const std::string&)
{
   return true;
}

void HostPlotReceiver::SetMaxGlDataPoints(const std::string&, Integer)
{
}

bool HostPlotReceiver::CreateXyPlotWindow(const std::string& name,
                                          const std::string& old_name, Real, Real, Real, Real,
                                          bool, const std::string& title,
                                          const std::string& x_axis, const std::string& y_axis,
                                          bool, bool)
{
   Plot& item = renamed_plot(name, old_name, "xy");
   item.x_axis = x_axis;
   item.y_axis = y_axis;
   if (!title.empty() && item.name.empty())
      item.name = title;
   return true;
}

bool HostPlotReceiver::DeleteXyPlot(const std::string& name)
{
   auto item = plots_.find(name);
   if (item == plots_.end())
      return true;
   finish(item->second);
   deleted_dropped_ += item->second.dropped;
   plots_.erase(item);
   return true;
}

bool HostPlotReceiver::AddXyPlotCurve(const std::string& name, int index,
                                      const std::string& title, UnsignedInt)
{
   if (index < 0)
      return false;
   Plot& item = plot(name, "xy");
   if (item.curves.size() <= static_cast<std::size_t>(index))
      item.curves.resize(static_cast<std::size_t>(index) + 1);
   item.curves[static_cast<std::size_t>(index)] = title;
   return true;
}

bool HostPlotReceiver::DeleteAllXyPlotCurves(const std::string& name, const std::string&)
{
   plot(name, "xy").curves.clear();
   return true;
}

bool HostPlotReceiver::DeleteXyPlotCurve(const std::string& name, int index)
{
   Plot& item = plot(name, "xy");
   if (index < 0 || static_cast<std::size_t>(index) >= item.curves.size())
      return false;
   item.curves.erase(item.curves.begin() + index);
   return true;
}

void HostPlotReceiver::ClearXyPlotData(const std::string& name)
{
   Plot& item = plot(name, "xy");
   item.batch.clear();
}

void HostPlotReceiver::XyPlotPenUp(const std::string&) {}
void HostPlotReceiver::XyPlotPenDown(const std::string&) {}

void HostPlotReceiver::XyPlotDarken(const std::string&, Integer, Integer, Integer) {}

void HostPlotReceiver::XyPlotLighten(const std::string&, Integer, Integer, Integer) {}

void HostPlotReceiver::XyPlotMarkPoint(const std::string&, Integer, Integer) {}
void HostPlotReceiver::XyPlotMarkBreak(const std::string&, Integer, Integer) {}

void HostPlotReceiver::XyPlotClearFromBreak(const std::string&, Integer, Integer, Integer)
{
}

void HostPlotReceiver::XyPlotChangeColor(const std::string&, Integer, UnsignedInt, Integer) {}

void HostPlotReceiver::XyPlotChangeMarker(const std::string&, Integer, Integer, int) {}

void HostPlotReceiver::XyPlotChangeWidth(const std::string&, Integer, Integer, int) {}

void HostPlotReceiver::XyPlotChangeStyle(const std::string&, Integer, Integer, int) {}

void HostPlotReceiver::XyPlotRescale(const std::string&) {}

void HostPlotReceiver::XyPlotCurveSettings(const std::string&, bool, Integer, Integer, bool,
                                           Integer, Integer, bool, Integer)
{
}

void HostPlotReceiver::SetXyPlotTitle(const std::string&, const std::string&)
{
}

void HostPlotReceiver::ShowXyPlotLegend(const std::string&)
{
}

bool HostPlotReceiver::RefreshXyPlot(const std::string& name)
{
   auto item = plots_.find(name);
   return item == plots_.end() || flush(item->second);
}

bool HostPlotReceiver::UpdateXyPlot(const std::string& name, const std::string& old_name,
                                    const Real& x_value, const Rvector& y_values,
                                    const std::string&, const std::string& x_axis,
                                    const std::string& y_axis, bool, bool)
{
   Plot& item = renamed_plot(name, old_name, "xy");
   item.x_axis = x_axis;
   item.y_axis = y_axis;
   return append(item, "{\"x\":" + number(x_value) + ",\"y\":" + values(y_values) + "}");
}

bool HostPlotReceiver::UpdateXyPlotData(const std::string& name, const Real& x_value,
                                        const Rvector& y_values, const Rvector*, const Rvector*)
{
   Plot& item = plot(name, "xy");
   return append(item, "{\"x\":" + number(x_value) + ",\"y\":" + values(y_values) + "}");
}

bool HostPlotReceiver::UpdateXyPlotCurve(const std::string& name, Integer curve,
                                         const Real x_value, const Real y_value,
                                         const Real, const Real)
{
   Plot& item = plot(name, "xy");
   if (curve < 0)
      return false;
   if (item.curves.size() <= static_cast<std::size_t>(curve))
      item.curves.resize(static_cast<std::size_t>(curve) + 1);
   std::string y_values = "[";
   for (std::size_t index = 0; index < item.curves.size(); ++index) {
      if (index != 0)
         y_values += ',';
      y_values += index == static_cast<std::size_t>(curve) ? number(y_value) : "null";
   }
   y_values += ']';
   return append(item, "{\"x\":" + number(x_value) + ",\"y\":" + y_values + "}");
}

bool HostPlotReceiver::DeactivateXyPlot(const std::string&)
{
   return true;
}

bool HostPlotReceiver::ActivateXyPlot(const std::string&)
{
   return true;
}

bool HostPlotReceiver::TakeXYAction(const std::string&, const std::string&)
{
   return true;
}

void HostPlotReceiver::finish_all()
{
   for (auto& entry : plots_)
      finish(entry.second);
}

std::size_t HostPlotReceiver::dropped_points() const
{
   std::size_t result = deleted_dropped_;
   for (const auto& entry : plots_)
      result += entry.second.dropped;
   return result;
}
