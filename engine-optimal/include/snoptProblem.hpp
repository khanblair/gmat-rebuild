//------------------------------------------------------------------------------
// snoptProblem.hpp: stand-in for the SNOPT problem class that CSALT calls.
//
// Only the methods that SnoptOptimizer.cpp calls are declared here. The class
// keeps plain copyable members, because SnoptOptimizer copies and assigns its
// Problem member. It does not include any IPOPT header.
//
// Argument order follows CSALT's calls:
//   setG(neNonlinear, neTotal, iGfun, jGvar)   1-based row and column indexes
//   setProblemSize(n, nF)                      nF counts the objective row
//   setUserR(ru, lenru)                        ru is CSALT's object pointer
//------------------------------------------------------------------------------
#ifndef CSALT_OPTIMAL_SNOPT_PROBLEM_HPP
#define CSALT_OPTIMAL_SNOPT_PROBLEM_HPP

#include <map>
#include <string>
#include <vector>

#include "snopt.h"

struct ProblemView;
struct SolverSettings;

class snoptProblemA
{
public:
   void setIntParameter(const char* name, int value);
   void setRealParameter(const char* name, double value);
   void setParameter(const char* text);
   void setProbName(const char* name);
   void setPrintFile(const char* fileName);
   void setUserFun(snoptUserFun userFun);
   void setSTOP(snoptStopFun stopFun);
   void setX(double* x, double* xLB, double* xUB, double* xmul, int* xstate);
   void setF(double* F, double* FLB, double* FUB, double* Fmul, int* Fstate);
   void setA(int lenA, int neA, int* iAfun, int* jAvar, double* A);
   void setG(int neNonlinear, int neTotal, int* iGfun, int* jGvar);
   void setProblemSize(int n, int nF);
   void setUserR(double* ru, int lenru);

   // Returns a SNOPT-style exit code. See problem_view.hpp for the codes.
   int solve(int start);

private:
   // Checks the stored data and copies it into a view for the solver.
   // Returns false, with a message on stderr, if this backend cannot solve it.
   bool prepare(ProblemView& view, SolverSettings& settings) const;

   std::map<std::string, int> intOptions_;
   std::map<std::string, double> realOptions_;
   std::string mode_ = "Minimize";
   std::string printFile_;
   std::string probName_;

   snoptUserFun userFun_ = nullptr;
   snoptStopFun stopFun_ = nullptr;

   double* x_ = nullptr;
   double* xLB_ = nullptr;
   double* xUB_ = nullptr;
   double* xmul_ = nullptr;
   double* F_ = nullptr;
   double* FLB_ = nullptr;
   double* FUB_ = nullptr;
   double* Fmul_ = nullptr;

   int lenA_ = 0;
   int neA_ = 0;
   int neNonlinear_ = 0;
   int neTotal_ = 0;
   std::vector<int> iGfun_;
   std::vector<int> jGvar_;

   int n_ = 0;
   int nF_ = 0;

   double* userData_ = nullptr;
   int userDataLen_ = 0;
};

#endif // CSALT_OPTIMAL_SNOPT_PROBLEM_HPP
