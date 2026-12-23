#ifndef GMAT_REBUILD_ENGINE_HOST_PLOT_RECEIVER_HPP
#define GMAT_REBUILD_ENGINE_HOST_PLOT_RECEIVER_HPP

#include <cstddef>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

#include "PlotReceiver.hpp"
#include "plot_view.hpp"
#include "protocol.hpp"

class HostPlotReceiver final : public PlotReceiver {
public:
   using FrameSink = std::function<bool(FrameType, const std::string&, std::size_t)>;

   explicit HostPlotReceiver(FrameSink sink);
   ~HostPlotReceiver() override = default;

   bool CreateGlPlotWindow(const std::string&, const std::string&, Real, Real,
                           Real, Real, bool, Integer) override;
   void SetGlSolarSystem(const std::string&, SolarSystem*) override;
   void SetGlObject(const std::string&, const StringArray&,
                    const std::vector<SpacePoint*>&) override;
   void SetGlCoordSystem(const std::string&, CoordinateSystem*, CoordinateSystem*,
                         CoordinateSystem*) override;
   void SetGl2dDrawingOption(const std::string&, const std::string&,
                             const std::string&, Integer) override;
   void SetGl3dDrawingOption(const std::string&, bool, bool, bool, bool, bool,
                             bool, bool, bool, bool, bool, bool, Integer) override;
   void SetGl3dViewOption(const std::string&, SpacePoint*, SpacePoint*, SpacePoint*,
                          Real, const Rvector3&, const Rvector3&, const Rvector3&,
                          const std::string&, bool, bool, bool) override;
   void SetGlDrawOrbitFlag(const std::string&, const std::vector<bool>&) override;
   void SetGlShowObjectFlag(const std::string&, const std::vector<bool>&) override;
   void SetGlUpdateFrequency(const std::string&, Integer) override;
   bool IsThere(const std::string&) override;
   bool InitializeGlPlot(const std::string&) override;
   bool RefreshGlPlot(const std::string&) override;
   bool DeleteGlPlot(const std::string&) override;
   bool SetGlEndOfRun(const std::string&) override;
   bool UpdateGlPlot(const std::string&, const std::string&, const StringArray&,
                     const Real&, const RealArray&, const RealArray&, const RealArray&,
                     const RealArray&, const RealArray&, const RealArray&,
                     const ColorMap&, const ColorMap&, bool, Integer, bool, bool,
                     bool) override;
   bool TakeGlAction(const std::string&, const std::string&) override;
   void SetMaxGlDataPoints(const std::string&, Integer) override;

   bool CreateXyPlotWindow(const std::string&, const std::string&, Real, Real,
                           Real, Real, bool, const std::string&, const std::string&,
                           const std::string&, bool, bool) override;
   bool DeleteXyPlot(const std::string&) override;
   bool AddXyPlotCurve(const std::string&, int, const std::string&, UnsignedInt) override;
   bool DeleteAllXyPlotCurves(const std::string&, const std::string&) override;
   bool DeleteXyPlotCurve(const std::string&, int) override;
   void ClearXyPlotData(const std::string&) override;
   void XyPlotPenUp(const std::string&) override;
   void XyPlotPenDown(const std::string&) override;
   void XyPlotDarken(const std::string&, Integer, Integer, Integer) override;
   void XyPlotLighten(const std::string&, Integer, Integer, Integer) override;
   void XyPlotMarkPoint(const std::string&, Integer, Integer) override;
   void XyPlotMarkBreak(const std::string&, Integer, Integer) override;
   void XyPlotClearFromBreak(const std::string&, Integer, Integer, Integer) override;
   void XyPlotChangeColor(const std::string&, Integer, UnsignedInt, Integer) override;
   void XyPlotChangeMarker(const std::string&, Integer, Integer, int) override;
   void XyPlotChangeWidth(const std::string&, Integer, Integer, int) override;
   void XyPlotChangeStyle(const std::string&, Integer, Integer, int) override;
   void XyPlotRescale(const std::string&) override;
   void XyPlotCurveSettings(const std::string&, bool, Integer, Integer, bool, Integer,
                            Integer, bool, Integer) override;
   void SetXyPlotTitle(const std::string&, const std::string&) override;
   void ShowXyPlotLegend(const std::string&) override;
   bool RefreshXyPlot(const std::string&) override;
   bool UpdateXyPlot(const std::string&, const std::string&, const Real&, const Rvector&,
                     const std::string&, const std::string&, const std::string&, bool,
                     bool) override;
   bool UpdateXyPlotData(const std::string&, const Real&, const Rvector&,
                         const Rvector*, const Rvector*) override;
   bool UpdateXyPlotCurve(const std::string&, Integer, const Real, const Real,
                          const Real, const Real) override;
   bool DeactivateXyPlot(const std::string&) override;
   bool ActivateXyPlot(const std::string&) override;
   bool TakeXYAction(const std::string&, const std::string&) override;

   bool CreateGroundTrackWindow(const std::string&, const std::string&, const std::string&,
                                Real, Real, Real, Real, bool) override;
   void SetGroundTrackOption(const std::string&, const std::string&,
                             const std::string&) override;
   bool UpdateGroundTrackData(const std::string&, double, const double*, int) override;
   bool TakeGroundTrackAction(const std::string&, const std::string&) override;
   bool CreateDynamicDataDisplay(const std::string&, const std::string&, const std::string&,
                                 Real, Real, Real, Real) override;
   bool SetDynamicDataTableSize(const std::string&, Integer, Integer) override;
   bool UpdateDynamicDataDisplay(const std::string&, std::vector<std::vector<DDD>>) override;
   bool DeleteDynamicData(const std::string&, const std::string&) override;
   bool SetDynamicDataTextColor(const std::string&, std::vector<std::vector<DDD>>) override;

   void finish_all();
   std::size_t dropped_points() const;

private:
   struct Plot {
      std::string name;
      std::string kind;
      std::string x_axis;
      std::string y_axis;
      std::vector<std::string> curves;
      std::vector<std::string> objects;
      std::vector<std::string> batch;
      bool opened = false;
      bool ended = false;
      bool transport_failed = false;
      std::size_t sent_points = 0;
      std::size_t dropped = 0;
      // Ground track: satellite count sent in plot-open.
      std::size_t satellites = 0;
      // Data display: table size from SetDynamicDataTableSize, sent in plot-open.
      std::size_t max_rows = 0;
      std::size_t max_cols = 0;
      // Orbit view and ground track: body at the origin of the plotted coordinate
      // system, sent as central_body in plot-open. Empty when the origin is not a body.
      std::string central_body;
      // Orbit view: switches and camera from SetGl3dDrawingOption and SetGl3dViewOption.
      OrbitViewSettings view;
      SolarSystem* solar = nullptr;
      CoordinateSystem* internal_cs = nullptr;
      CoordinateSystem* view_cs = nullptr;
      std::unique_ptr<CoordinateSystem> ecliptic_cs;
      // Ground track satellites or data display cells that were not sent. Counted
      // apart from `dropped`, which counts points, and reported in plot-end.
      std::size_t dropped_detail = 0;
   };

   Plot& plot(const std::string& name, const std::string& kind);
   Plot& renamed_plot(const std::string& name, const std::string& old_name,
                      const std::string& kind);
   bool open(Plot& plot);
   bool flush(Plot& plot);
   void finish(Plot& plot);
   bool append(Plot& plot, const std::string& point);
   static std::string number(double value);
   static std::string strings(const std::vector<std::string>& values);
   static std::string values(const Rvector& vector);
   static std::string orbit_reference(Plot& plot, Real time);
   static std::string color(UnsignedInt color_value);
   static std::string cell(std::size_t row, std::size_t col, const DDD& item,
                           bool& text_truncated);
   bool send(FrameType type, const std::string& payload, std::size_t points = 0);

   FrameSink sink_;
   std::map<std::string, Plot> plots_;
   std::size_t deleted_dropped_ = 0;
};

#endif
