//------------------------------------------------------------------------------
// Calls CSALT's STOP callback (StopOptimizer in SNOPTFunctionWrapper.cpp).
//
// CSALT's callback takes about 60 arguments, and it reads only a few. The
// others are passed as zeroed locals. CSALT's own argument names do not match
// what it prints, so the mapping here follows what CSALT uses:
//   prInf (printed "Step")         -> the step length
//   duInf (printed "Feasible")     -> the primal infeasibility, which CSALT's
//                                     CheckSolutionFeasibility takes first
//   vimax (printed "Optimal")      -> the dual infeasibility, taken second
//   PenNrm (printed "Merit")       -> the raw objective
// The callback reads cw as CSALT's SnoptOptimizer object, so cw is the user
// pointer that setUserR stored.
//------------------------------------------------------------------------------
#include "stop_callback.hpp"

int CallStopFunction(const ProblemView& view, const IterationValues& values)
{
   SNOPT_INTEGER iAbort = 0;
   SNOPT_INTEGER ktcond[2] = {0, 0};
   SNOPT_INTEGER mjrPrt = 0;
   SNOPT_INTEGER minimz = 1;
   SNOPT_INTEGER m = view.m + 1;
   SNOPT_INTEGER maxS = 0;
   SNOPT_INTEGER n = view.n;
   SNOPT_INTEGER nb = view.n + view.m + 1;
   SNOPT_INTEGER nnCon0 = 0;
   SNOPT_INTEGER nnCon = 0;
   SNOPT_INTEGER nnObj0 = 0;
   SNOPT_INTEGER nnObj = 0;
   SNOPT_INTEGER nS = 0;
   SNOPT_INTEGER itn = values.iteration;
   SNOPT_INTEGER nMajor = values.iteration;
   SNOPT_INTEGER nMinor = 0;
   SNOPT_INTEGER nSwap = 0;
   SNOPT_DOUBLE condHz = 0.0;
   SNOPT_INTEGER iObj = 1;
   SNOPT_DOUBLE sclObj = 1.0;
   SNOPT_DOUBLE objAdd = 0.0;
   SNOPT_DOUBLE fMrt = 0.0;
   SNOPT_DOUBLE penNrm = values.objective;
   SNOPT_DOUBLE stepValue = values.step;
   SNOPT_DOUBLE prInf = values.step;
   SNOPT_DOUBLE duInf = values.feasibility;
   SNOPT_DOUBLE vimax = values.optimality;
   SNOPT_DOUBLE virel = 0.0;
   SNOPT_INTEGER ne = 0;
   SNOPT_INTEGER nlocJ = 0;
   SNOPT_INTEGER negCon = 0;
   SNOPT_INTEGER lencu = 0;
   SNOPT_INTEGER leniu = 0;
   SNOPT_INTEGER lenru = view.userDataLen;
   SNOPT_INTEGER lencw = 0;
   SNOPT_INTEGER leniw = 0;
   SNOPT_INTEGER lenrw = 0;

   SNOPT_INTEGER hs[1] = {0};
   SNOPT_INTEGER locJ[1] = {0};
   SNOPT_INTEGER indJ[1] = {0};
   SNOPT_INTEGER iuDummy[1] = {0};
   SNOPT_INTEGER iwDummy[1] = {0};
   SNOPT_DOUBLE jcol[1] = {0.0};
   SNOPT_DOUBLE ascale[1] = {1.0};
   SNOPT_DOUBLE bl[1] = {0.0};
   SNOPT_DOUBLE bu[1] = {0.0};
   SNOPT_DOUBLE fCon[1] = {0.0};
   SNOPT_DOUBLE gCon[1] = {0.0};
   SNOPT_DOUBLE gObj[1] = {0.0};
   SNOPT_DOUBLE yCon[1] = {0.0};
   SNOPT_DOUBLE pi[1] = {0.0};
   SNOPT_DOUBLE rc[1] = {0.0};
   SNOPT_DOUBLE rg[1] = {0.0};
   SNOPT_DOUBLE xDummy[1] = {0.0};
   SNOPT_DOUBLE rwDummy[1] = {0.0};
   char cu[1] = {0};
   char* cw = reinterpret_cast<char*>(view.userData);

   view.stopFun(&iAbort, ktcond, &mjrPrt, &minimz, &m, &maxS, &n, &nb,
                &nnCon0, &nnCon, &nnObj0, &nnObj, &nS, &itn, &nMajor,
                &nMinor, &nSwap, &condHz, &iObj, &sclObj, &objAdd, &fMrt,
                &penNrm, &stepValue, &prInf, &duInf, &vimax, &virel, hs,
                &ne, &nlocJ, locJ, indJ, jcol, &negCon, ascale, bl, bu,
                fCon, gCon, gObj, yCon, pi, rc, rg, xDummy, cu, &lencu,
                iuDummy, &leniu, view.userData, &lenru, cw, &lencw,
                iwDummy, &leniw, rwDummy, &lenrw);
   return static_cast<int>(iAbort);
}
