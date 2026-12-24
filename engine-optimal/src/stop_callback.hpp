//------------------------------------------------------------------------------
// stop_callback.hpp: calls CSALT's STOP callback from the IPOPT backend.
//------------------------------------------------------------------------------
#ifndef CSALT_OPTIMAL_STOP_CALLBACK_HPP
#define CSALT_OPTIMAL_STOP_CALLBACK_HPP

#include "problem_view.hpp"

// Values for one iteration, as IPOPT reports them.
struct IterationValues
{
   int iteration;
   double step;          // alpha_pr
   double feasibility;   // inf_pr
   double optimality;    // inf_du
   double objective;     // raw objective (user row 0)
};

// Calls CSALT's STOP callback and returns the abort flag it sets (0 = go on).
int CallStopFunction(const ProblemView& view, const IterationValues& values);

#endif // CSALT_OPTIMAL_STOP_CALLBACK_HPP
