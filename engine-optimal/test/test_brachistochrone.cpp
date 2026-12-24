//------------------------------------------------------------------------------
// Runs NASA's brachistochrone CSALT driver, unchanged, on the IPOPT-backed
// optimizer, and checks the final time against the analytic answer.
//
// The sample (application/samples/CSALT/1-Brachistochrone) starts at (0, 0)
// at rest, and must reach x = 1 with y and v free. The best path to a vertical
// line leaves it horizontally, so it is the first half cycloid, with
// theta = pi. For x = r (theta - sin theta) and x_f = 1 this gives r = 1/pi, and
// the time is t = theta * sqrt(r / g) = sqrt(pi / g). The sample uses g = 32.174.
//
// Tolerance: 1e-3 relative. The sample's mesh and the solver's tolerances bound
// the error; the value is not tuned to pass.
//
// The sample's own main() waits for Enter, so this file has its own main().
//------------------------------------------------------------------------------
#include "Driver.hpp"
#include "Phase.hpp"
#include "Trajectory.hpp"

#include <cmath>
#include <cstdio>
#include <vector>

namespace {

const double kGravity = 32.174;
const double kPi = 3.14159265358979323846;
const double kRelativeTolerance = 1.0e-3;

class BrachistochroneRun : public Driver
{
public:
   BrachistochroneRun() : Driver("Brachistochrone") {}

   // Final time of the single phase, read after Run() has optimized.
   double FinalTime()
   {
      if (traj == nullptr)
         return -1.0;
      std::vector<Phase*> phases = traj->GetPhaseList();
      if (phases.empty())
         return -1.0;
      Rvector times = phases[0]->GetTimeVector();
      return times(times.GetSize() - 1);
   }
};

} // namespace

int main()
{
   BrachistochroneRun driver;
   Integer runFlag = driver.Run();
   double finalTime = driver.FinalTime();

   const double expected = std::sqrt(kPi / kGravity);
   const double relativeError = std::fabs(finalTime - expected) / expected;
   std::printf("Run flag %d\n", static_cast<int>(runFlag));
   std::printf("Final time %.8f  analytic %.8f  relative error %.3e\n",
               finalTime, expected, relativeError);

   const bool passed = runFlag == 0 && finalTime > 0.0 &&
                       relativeError <= kRelativeTolerance;
   std::printf("%s: brachistochrone final time\n", passed ? "PASS" : "FAIL");
   return passed ? 0 : 1;
}
