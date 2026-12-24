//------------------------------------------------------------------------------
// snoptProblemA: stand-in for the SNOPT problem class that CSALT calls.
//
// This file stores what CSALT sets, checks that the problem is one this backend
// solves, and passes it to the IPOPT solver in ipopt_solve.cpp. It has no IPOPT
// header and does not use the SNOPT library.
//------------------------------------------------------------------------------
#include "snoptProblem.hpp"

#include "problem_view.hpp"

#include <cctype>
#include <cstdio>

namespace {

std::string LowerCase(const char* text)
{
   std::string result = text ? text : "";
   for (size_t i = 0; i < result.size(); ++i)
      result[i] = static_cast<char>(std::tolower(static_cast<unsigned char>(result[i])));
   return result;
}

// Returns the canonical mode name, or an empty string if text is not a mode.
std::string ModeName(const char* text)
{
   std::string key = LowerCase(text);
   if (key == "minimize")
      return "Minimize";
   if (key == "maximize")
      return "Maximize";
   if (key == "feasible point")
      return "Feasible point";
   return "";
}

bool Refuse(const char* reason)
{
   std::fprintf(stderr, "snoptProblemA refused the solve: %s\n", reason);
   return false;
}

int IntOption(const std::map<std::string, int>& options,
              const std::string& key, int fallback)
{
   std::map<std::string, int>::const_iterator found = options.find(key);
   return found == options.end() ? fallback : found->second;
}

double RealOption(const std::map<std::string, double>& options,
                  const std::string& key, double fallback)
{
   std::map<std::string, double>::const_iterator found = options.find(key);
   return found == options.end() ? fallback : found->second;
}

} // namespace

//------------------------------------------------------------------------------
// Setters: these keep what CSALT passes. Options this backend does not use
// (scaling flags, print files for SNOPT's summary, and so on) are stored and
// then ignored, so they never fail a solve.
//------------------------------------------------------------------------------
void snoptProblemA::setIntParameter(const char* name, int value)
{
   intOptions_[LowerCase(name)] = value;
}

void snoptProblemA::setRealParameter(const char* name, double value)
{
   realOptions_[LowerCase(name)] = value;
}

void snoptProblemA::setParameter(const char* text)
{
   // Only the three mode names change the solve. Other text, such as
   // "Suppress parameters", is ignored.
   std::string mode = ModeName(text);
   if (!mode.empty())
      mode_ = mode;
}

void snoptProblemA::setProbName(const char* name)
{
   probName_ = name ? name : "";
}

void snoptProblemA::setPrintFile(const char* fileName)
{
   printFile_ = fileName ? fileName : "";
}

void snoptProblemA::setUserFun(snoptUserFun userFun)
{
   userFun_ = userFun;
}

void snoptProblemA::setSTOP(snoptStopFun stopFun)
{
   stopFun_ = stopFun;
}

void snoptProblemA::setX(double* x, double* xLB, double* xUB, double* xmul,
                         int* xstate)
{
   x_ = x;
   xLB_ = xLB;
   xUB_ = xUB;
   xmul_ = xmul;
   (void)xstate; // CSALT's state flags are not needed by IPOPT
}

void snoptProblemA::setF(double* F, double* FLB, double* FUB, double* Fmul,
                         int* Fstate)
{
   F_ = F;
   FLB_ = FLB;
   FUB_ = FUB;
   Fmul_ = Fmul;
   (void)Fstate; // CSALT's state flags are not needed by IPOPT
}

void snoptProblemA::setA(int lenA, int neA, int* iAfun, int* jAvar, double* A)
{
   // The linear part. CSALT sets it empty; solve() refuses anything else.
   lenA_ = lenA;
   neA_ = neA;
   (void)iAfun;
   (void)jAvar;
   (void)A;
}

void snoptProblemA::setG(int neNonlinear, int neTotal, int* iGfun, int* jGvar)
{
   neNonlinear_ = neNonlinear;
   neTotal_ = neTotal;
   iGfun_.clear();
   jGvar_.clear();
   for (int k = 0; k < neTotal && iGfun && jGvar; ++k)
   {
      iGfun_.push_back(iGfun[k]);
      jGvar_.push_back(jGvar[k]);
   }
}

void snoptProblemA::setProblemSize(int n, int nF)
{
   n_ = n;
   nF_ = nF;
}

void snoptProblemA::setUserR(double* ru, int lenru)
{
   // CSALT passes its SnoptOptimizer pointer here. It is handed back to the
   // user function and the STOP callback as the same pointer.
   userData_ = ru;
   userDataLen_ = lenru;
}

//------------------------------------------------------------------------------
// solve
//------------------------------------------------------------------------------
int snoptProblemA::solve(int start)
{
   (void)start; // IPOPT always starts cold from CSALT's guess
   ProblemView view;
   SolverSettings settings;
   if (!prepare(view, settings))
      return kCodeUnrecoverable;
   return SolveWithIpopt(view, settings);
}

bool snoptProblemA::prepare(ProblemView& view, SolverSettings& settings) const
{
   if (n_ <= 0 || nF_ < 1)
      return Refuse("problem size is not set");
   if (!x_ || !xLB_ || !xUB_ || !xmul_)
      return Refuse("decision vector pointers are not set");
   if (!F_ || !FLB_ || !FUB_ || !Fmul_)
      return Refuse("function vector pointers are not set");
   if (!userFun_)
      return Refuse("user function is not set");
   if (lenA_ > 0 || neA_ > 0)
      return Refuse("linear constraints are not supported");
   if (neNonlinear_ != neTotal_)
      return Refuse("linear Jacobian entries are not supported");
   if (static_cast<int>(iGfun_.size()) != neTotal_)
      return Refuse("sparsity pattern does not match its count");
   for (size_t k = 0; k < iGfun_.size(); ++k)
   {
      if (iGfun_[k] < 1 || iGfun_[k] > nF_ || jGvar_[k] < 1 || jGvar_[k] > n_)
         return Refuse("sparsity index is out of range");
   }
   if (IntOption(intOptions_, "objective row", 1) != 1)
      return Refuse("the objective row must be row 1");

   if (mode_ == "Minimize")
      settings.objectiveSign = 1;
   else if (mode_ == "Maximize")
      settings.objectiveSign = -1;
   else
      settings.objectiveSign = 0; // Feasible point: the objective is ignored

   int majorLimit = IntOption(intOptions_, "major iterations limit", 3000);
   int totalLimit = IntOption(intOptions_, "iterations limit", 300000);
   settings.maxIterations = majorLimit < totalLimit ? majorLimit : totalLimit;
   settings.optimalityTol =
      RealOption(realOptions_, "major optimality tolerance", 1.0e-4);
   settings.feasibilityTol =
      RealOption(realOptions_, "major feasibility tolerance", 1.0e-6);
   // Scale Option 0 means CSALT has already scaled the problem.
   settings.skipScaling = IntOption(intOptions_, "scale option", 1) == 0;
   // CSALT sets Major Print Level 0 for silent runs; anything else prints.
   settings.printLevel =
      IntOption(intOptions_, "major print level", 1) == 0 ? 0 : 5;
   settings.outputFile = printFile_;

   view.n = n_;
   view.m = nF_ - 1;
   view.x = x_;
   view.xLB = xLB_;
   view.xUB = xUB_;
   view.xmul = xmul_;
   view.F = F_;
   view.FLB = FLB_;
   view.FUB = FUB_;
   view.Fmul = Fmul_;
   view.iGfun = iGfun_;
   view.jGvar = jGvar_;
   view.userFun = userFun_;
   view.stopFun = stopFun_;
   view.userData = userData_;
   view.userDataLen = userDataLen_;
   return true;
}
