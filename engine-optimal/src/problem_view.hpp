//------------------------------------------------------------------------------
// problem_view.hpp: the data one solve needs, without any IPOPT type.
//
// snoptProblem.cpp fills these structs from CSALT's calls. ipopt_solve.cpp
// reads them and writes the answer back into CSALT's arrays.
//------------------------------------------------------------------------------
#ifndef CSALT_OPTIMAL_PROBLEM_VIEW_HPP
#define CSALT_OPTIMAL_PROBLEM_VIEW_HPP

#include <string>
#include <vector>

#include "snopt.h"

// Exit codes CSALT reads (SnoptOptimizer.cpp and Trajectory.cpp):
//   1 to 9   solved (CSALT treats this range as success)
//   13       infeasible problem (SNOPT's "nonlinear infeasibilities" code)
//   31       resource limit, such as the iteration limit
//   41       numerical difficulties; CSALT may refine the mesh
//   71       stopped by the user
//   91       unrecoverable failure: outside every range CSALT reads
const int kCodeSolved = 1;
const int kCodeInfeasible = 13;
const int kCodeResourceLimit = 31;
const int kCodeNumerical = 41;
const int kCodeUserStop = 71;
const int kCodeUnrecoverable = 91;

// Everything one solve needs. The pointers are CSALT's arrays; the solver
// writes the results into them.
struct ProblemView
{
   int n = 0;
   int m = 0;   // number of constraint rows; F has m + 1 entries
   double* x = nullptr;
   double* xLB = nullptr;
   double* xUB = nullptr;
   double* xmul = nullptr;
   double* F = nullptr;
   double* FLB = nullptr;
   double* FUB = nullptr;
   double* Fmul = nullptr;
   std::vector<int> iGfun;   // 1-based objective or constraint row per entry
   std::vector<int> jGvar;   // 1-based variable per entry
   snoptUserFun userFun = nullptr;
   snoptStopFun stopFun = nullptr;
   double* userData = nullptr;   // CSALT's object pointer, handed back unchanged
   int userDataLen = 0;
};

struct SolverSettings
{
   double optimalityTol = 1.0e-4;
   double feasibilityTol = 1.0e-6;
   int maxIterations = 3000;
   int printLevel = 5;
   bool skipScaling = false;
   int objectiveSign = 1;   // 1 minimize, -1 maximize, 0 feasible point
   std::string outputFile;  // empty: no output file
};

// Solves the problem with IPOPT and returns one of the codes above.
int SolveWithIpopt(const ProblemView& view, const SolverSettings& settings);

#endif // CSALT_OPTIMAL_PROBLEM_VIEW_HPP
