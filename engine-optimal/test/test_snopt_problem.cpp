//------------------------------------------------------------------------------
// Class-level checks for the snoptProblemA stand-in. Each case sets up a small
// problem through the same calls CSALT makes, solves it, and checks the answer.
//
// Cases:
//   1. Two variables, min x1^2 + x2^2 with x1 + x2 >= 1. Known answer:
//      x = (0.5, 0.5), objective 0.5, Fmul[1] = 1. Checks the constraint
//      multiplier sign.
//   2. Same objective, with x1 >= 1 as a bound. Known answer: x = (1, 0),
//      objective 1, xmul[0] = 2. Checks the bound multiplier sign.
//   3. Infeasible: x1^2 + x2^2 <= 1 and x1 + x2 >= 3. Must not return 1 to 9.
//   4. The user function asks to stop on its second call. Must return 71.
//
// Tolerance: 1e-3 on x and on multipliers. The solver's optimality tolerance
// (1e-4, CSALT's setting) bounds the error of the solution, and this leaves a
// margin above it.
//------------------------------------------------------------------------------
#include "snoptProblem.hpp"

#include <cmath>
#include <cstdio>

namespace {

const double kInfinity = 1.0e20;
const double kTolerance = 1.0e-3;

// Fills F (objective row first) and G (sparsity order) at x.
typedef void (*Evaluator)(const double* x, double* F, double* G);

// Passed through CSALT's user-data pointer to the user function.
struct TestHook
{
   Evaluator evaluate;
   int stopAtCall;   // 0 = never; otherwise ask to stop on this call
   int calls;
};

void UserFunction(SNOPT_INTEGER* Status, SNOPT_INTEGER* n,
                  SNOPT_DOUBLE x[], SNOPT_INTEGER* needF, SNOPT_INTEGER* nF,
                  SNOPT_DOUBLE F[], SNOPT_INTEGER* needG, SNOPT_INTEGER* neG,
                  SNOPT_DOUBLE G[], char* cu, SNOPT_INTEGER* lencu,
                  SNOPT_INTEGER iu[], SNOPT_INTEGER* leniu,
                  SNOPT_DOUBLE ru[], SNOPT_INTEGER* lenru)
{
   (void)n;
   (void)needF;
   (void)nF;
   (void)needG;
   (void)neG;
   (void)cu;
   (void)lencu;
   (void)iu;
   (void)leniu;
   (void)lenru;
   TestHook* hook = reinterpret_cast<TestHook*>(ru);
   hook->evaluate(x, F, G);
   hook->calls += 1;
   if (hook->stopAtCall > 0 && hook->calls >= hook->stopAtCall)
      *Status = -2;
}

// Objective x1^2 + x2^2 in row 0, constraint x1 + x2 in row 1.
void EvaluateQuadratic(const double* x, double* F, double* G)
{
   F[0] = x[0] * x[0] + x[1] * x[1];
   F[1] = x[0] + x[1];
   G[0] = 2.0 * x[0];
   G[1] = 2.0 * x[1];
   G[2] = 1.0;
   G[3] = 1.0;
}

// Objective in row 0; x1^2 + x2^2 in row 1; x1 + x2 in row 2.
void EvaluateInfeasible(const double* x, double* F, double* G)
{
   F[0] = x[0] * x[0] + x[1] * x[1];
   F[1] = F[0];
   F[2] = x[0] + x[1];
   G[0] = 2.0 * x[0];
   G[1] = 2.0 * x[1];
   G[2] = 2.0 * x[0];
   G[3] = 2.0 * x[1];
   G[4] = 1.0;
   G[5] = 1.0;
}

// One problem as CSALT would describe it.
struct Problem
{
   Evaluator evaluate;
   int nF;
   int nnz;
   int iGfun[6];
   int jGvar[6];
   double xLB[2];
   double xUB[2];
   double FLB[3];
   double FUB[3];
   int stopAt;
};

struct Result
{
   int code;
   double x[2];
   double xmul[2];
   double F[3];
   double Fmul[3];
};

Problem QuadraticProblem(double lowerX0, double sumLower, double sumUpper,
                         int stopAt)
{
   static const int iG[4] = {1, 1, 2, 2};
   static const int jG[4] = {1, 2, 1, 2};
   Problem p;
   p.evaluate = EvaluateQuadratic;
   p.nF = 2;
   p.nnz = 4;
   for (int k = 0; k < 4; ++k)
   {
      p.iGfun[k] = iG[k];
      p.jGvar[k] = jG[k];
   }
   p.xLB[0] = lowerX0;
   p.xLB[1] = -10.0;
   p.xUB[0] = 10.0;
   p.xUB[1] = 10.0;
   p.FLB[0] = -kInfinity;
   p.FLB[1] = sumLower;
   p.FUB[0] = kInfinity;
   p.FUB[1] = sumUpper;
   p.FLB[2] = 0.0;
   p.FUB[2] = 0.0;
   p.stopAt = stopAt;
   return p;
}

Problem InfeasibleProblem()
{
   static const int iG[6] = {1, 1, 2, 2, 3, 3};
   static const int jG[6] = {1, 2, 1, 2, 1, 2};
   Problem p;
   p.evaluate = EvaluateInfeasible;
   p.nF = 3;
   p.nnz = 6;
   for (int k = 0; k < 6; ++k)
   {
      p.iGfun[k] = iG[k];
      p.jGvar[k] = jG[k];
   }
   p.xLB[0] = -10.0;
   p.xLB[1] = -10.0;
   p.xUB[0] = 10.0;
   p.xUB[1] = 10.0;
   p.FLB[0] = -kInfinity;
   p.FUB[0] = kInfinity;
   p.FLB[1] = -kInfinity;   // x1^2 + x2^2 <= 1
   p.FUB[1] = 1.0;
   p.FLB[2] = 3.0;          // x1 + x2 >= 3
   p.FUB[2] = kInfinity;
   p.stopAt = 0;
   return p;
}

// Runs one problem through the same calls CSALT's SnoptOptimizer makes.
Result Solve(const Problem& problem)
{
   double x[2] = {0.9, 0.2};   // CSALT's starting guess
   double xLB[2] = {problem.xLB[0], problem.xLB[1]};
   double xUB[2] = {problem.xUB[0], problem.xUB[1]};
   double xmul[2] = {0.0, 0.0};
   SNOPT_INTEGER xstate[2] = {0, 0};
   double F[3] = {0.0, 0.0, 0.0};
   double FLB[3] = {problem.FLB[0], problem.FLB[1], problem.FLB[2]};
   double FUB[3] = {problem.FUB[0], problem.FUB[1], problem.FUB[2]};
   double Fmul[3] = {0.0, 0.0, 0.0};
   SNOPT_INTEGER Fstate[3] = {0, 0, 0};
   SNOPT_INTEGER iG[6];
   SNOPT_INTEGER jG[6];
   for (int k = 0; k < problem.nnz; ++k)
   {
      iG[k] = problem.iGfun[k];
      jG[k] = problem.jGvar[k];
   }
   TestHook hook = {problem.evaluate, problem.stopAt, 0};

   snoptProblemA solver;
   solver.setIntParameter("Major Print Level", 0);
   solver.setProbName("csalt-stand-in-check");
   solver.setUserFun(UserFunction);
   solver.setX(x, xLB, xUB, xmul, xstate);
   solver.setF(F, FLB, FUB, Fmul, Fstate);
   solver.setA(0, 0, nullptr, nullptr, nullptr);
   solver.setG(problem.nnz, problem.nnz, iG, jG);
   solver.setProblemSize(2, problem.nF);
   solver.setUserR(reinterpret_cast<double*>(&hook), 500);

   Result result;
   result.code = solver.solve(0);
   for (int i = 0; i < 2; ++i)
   {
      result.x[i] = x[i];
      result.xmul[i] = xmul[i];
   }
   for (int i = 0; i < 3; ++i)
   {
      result.F[i] = F[i];
      result.Fmul[i] = Fmul[i];
   }
   return result;
}

bool Near(double a, double b)
{
   return std::fabs(a - b) <= kTolerance;
}

bool CheckMinimumWithConstraint()
{
   Result r = Solve(QuadraticProblem(-10.0, 1.0, kInfinity, 0));
   std::printf("  code %d  x (%.6f, %.6f)  f %.6f  Fmul[1] %.6f\n", r.code,
               r.x[0], r.x[1], r.F[0], r.Fmul[1]);
   if (r.code != 1)
      return false;
   if (!Near(r.x[0], 0.5) || !Near(r.x[1], 0.5) || !Near(r.F[0], 0.5))
      return false;
   if (!Near(r.Fmul[1], 1.0))
      return false;
   // Stationarity: grad f = J' Fmul + xmul, with grad f = (2 x1, 2 x2).
   return Near(2.0 * r.x[0], r.Fmul[1] + r.xmul[0]) &&
          Near(2.0 * r.x[1], r.Fmul[1] + r.xmul[1]);
}

bool CheckMinimumWithBound()
{
   Result r = Solve(QuadraticProblem(1.0, -kInfinity, 100.0, 0));
   std::printf("  code %d  x (%.6f, %.6f)  f %.6f  xmul[0] %.6f\n", r.code,
               r.x[0], r.x[1], r.F[0], r.xmul[0]);
   if (r.code != 1)
      return false;
   if (!Near(r.x[0], 1.0) || !Near(r.x[1], 0.0) || !Near(r.F[0], 1.0))
      return false;
   if (!Near(r.xmul[0], 2.0) || r.xmul[0] < 0.0)
      return false;
   return Near(2.0 * r.x[0], r.Fmul[1] + r.xmul[0]) &&
          Near(2.0 * r.x[1], r.Fmul[1] + r.xmul[1]);
}

bool CheckInfeasibleFails()
{
   Result r = Solve(InfeasibleProblem());
   std::printf("  code %d\n", r.code);
   return r.code < 1 || r.code > 9;
}

bool CheckUserStop()
{
   Result r = Solve(QuadraticProblem(-10.0, 1.0, kInfinity, 2));
   std::printf("  code %d\n", r.code);
   return r.code == 71;
}

int Report(const char* name, bool passed)
{
   std::printf("%s: %s\n", passed ? "PASS" : "FAIL", name);
   return passed ? 0 : 1;
}

} // namespace

int main()
{
   int failures = 0;
   failures += Report("two-variable minimum with a constraint",
                      CheckMinimumWithConstraint());
   failures += Report("two-variable minimum with an active bound",
                      CheckMinimumWithBound());
   failures += Report("infeasible problem reports failure",
                      CheckInfeasibleFails());
   failures += Report("user stop returns 71", CheckUserStop());
   return failures == 0 ? 0 : 1;
}
