#ifndef GMAT_REBUILD_ENGINE_HOST_PLOT_VIEW_HPP
#define GMAT_REBUILD_ENGINE_HOST_PLOT_VIEW_HPP

// Orbit view settings for plot-open: the switches and the camera the script sets.
// Header only, so the build script needs no new object file.

#include <cmath>
#include <iomanip>
#include <limits>
#include <sstream>
#include <string>

#include "CoordinateSystem.hpp"
#include "Rvector3.hpp"
#include "SpacePoint.hpp"
#include "plot_limits.hpp"
#include "protocol.hpp"

// Name of the body at the origin of a coordinate system, or "" when the origin is not a
// celestial body (a barycentre or a spacecraft) or there is no origin.
inline std::string celestial_body_name(const CoordinateSystem* system)
{
   if (system == nullptr)
      return "";
   const SpacePoint* origin = system->GetOrigin();
   if (origin == nullptr || !origin->IsOfType(Gmat::CELESTIAL_BODY))
      return "";
   return origin->GetName();
}

// The central_body field of plot-open, for the kinds that have one. Empty otherwise.
inline std::string central_body_field(const std::string& kind, const std::string& body)
{
   const bool has_body = kind == "orbit-view" || kind == "ground-track";
   if (!has_body || body.empty())
      return "";
   return "," + json_value("central_body", body);
}

// A view reference from the script: a fixed vector when `is_vector`, else a space object.
struct ViewReference {
   SpacePoint* object;
   bool is_vector;
   Rvector3 vector;
};

// The switches and camera of an orbit view. The camera is set only when every reference
// resolves to a fixed point in the plot's frame, so a camera is never a guess.
struct OrbitViewSettings {
   bool axes = false;
   bool xy_plane = false;
   bool ecliptic_plane = false;
   bool grid = false;
   bool sun_line = false;
   bool use_initial_view = false;
   bool camera_set = false;
   double eye[3] = {0.0, 0.0, 0.0};
   double target[3] = {0.0, 0.0, 0.0};
   double up[3] = {0.0, 0.0, 1.0};

   void set_switches(bool axes_on, bool xy_on, bool ecliptic_on, bool grid_on, bool sun_on,
                     bool initial_on)
   {
      axes = axes_on;
      xy_plane = xy_on;
      ecliptic_plane = ecliptic_on;
      grid = grid_on;
      sun_line = sun_on;
      use_initial_view = initial_on;
   }
};

// A fixed point of the plot's frame. A vector is fixed. A body is fixed only when it is the
// body at the origin of the plot's frame, because any other body or a spacecraft moves.
inline bool fixed_point(const ViewReference& ref, const std::string& central_body,
                        double out[3])
{
   if (ref.is_vector) {
      for (int i = 0; i < 3; ++i)
         out[i] = ref.vector.Get(i);
      return true;
   }
   if (ref.object == nullptr || central_body.empty() ||
       !ref.object->IsOfType(Gmat::CELESTIAL_BODY) || ref.object->GetName() != central_body)
      return false;
   out[0] = 0.0;
   out[1] = 0.0;
   out[2] = 0.0;
   return true;
}

// Unit vector of a view up axis name, as GMAT's OrbitViewCanvas reads it.
inline bool up_vector(const std::string& axis, double out[3])
{
   const double x = axis == "X" ? 1.0 : (axis == "-X" ? -1.0 : 0.0);
   const double y = axis == "Y" ? 1.0 : (axis == "-Y" ? -1.0 : 0.0);
   const double z = axis == "Z" ? 1.0 : (axis == "-Z" ? -1.0 : 0.0);
   if (x == 0.0 && y == 0.0 && z == 0.0)
      return false;
   out[0] = x;
   out[1] = y;
   out[2] = z;
   return true;
}

// Sets the camera as GMAT does: the eye is the reference plus the scaled view point, the
// target is the view direction, and the up vector comes from the up axis name.
inline void set_camera(OrbitViewSettings& view, const std::string& central_body,
                       const ViewReference& point_ref, const ViewReference& point,
                       const ViewReference& direction, double scale,
                       const std::string& up_axis)
{
   double ref[3];
   double offset[3];
   double target[3];
   double up[3];
   view.camera_set = fixed_point(point_ref, central_body, ref) &&
                     fixed_point(point, central_body, offset) &&
                     fixed_point(direction, central_body, target) &&
                     up_vector(up_axis, up);
   for (int i = 0; view.camera_set && i < 3; ++i) {
      view.eye[i] = ref[i] + scale * offset[i];
      view.target[i] = target[i];
      view.up[i] = up[i];
      if (!std::isfinite(view.eye[i]) || !std::isfinite(view.target[i]))
         view.camera_set = false;
   }
}

inline std::string view_number(double value)
{
   std::ostringstream result;
   result << std::setprecision(std::numeric_limits<double>::max_digits10) << value;
   return result.str();
}

inline std::string view_triple(const double value[3])
{
   return "[" + view_number(value[0]) + "," + view_number(value[1]) + "," +
          view_number(value[2]) + "]";
}

// The view block of plot-open: `,"view":{...}` for orbit views, empty for other kinds.
inline std::string view_field(const std::string& kind, const OrbitViewSettings& view)
{
   if (kind != "orbit-view")
      return "";
   std::string result = ",\"view\":{\"axes\":" + std::string(view.axes ? "true" : "false") +
                        ",\"xy_plane\":" + (view.xy_plane ? "true" : "false") +
                        ",\"ecliptic_plane\":" + (view.ecliptic_plane ? "true" : "false") +
                        ",\"grid\":" + (view.grid ? "true" : "false") +
                        ",\"sun_line\":" + (view.sun_line ? "true" : "false") +
                        ",\"use_initial_view\":" +
                        (view.use_initial_view ? "true" : "false");
   if (view.camera_set)
      result += ",\"camera\":{\"eye\":" + view_triple(view.eye) +
                ",\"target\":" + view_triple(view.target) +
                ",\"up\":" + view_triple(view.up) + "}";
   return result + "}";
}

#endif
