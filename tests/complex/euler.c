#include <assert.h>
#include <complex.h>
// Put this *after* complex.h, as fenv.h used to undefine `complex`
#include <fenv.h>
#include <math.h>
#include <stdio.h>

int main(void) {
    // Check that `complex double` is parsed correctly (this is the previously alluded to bug)
    complex double i = I;
    // Apply Euler's identity, which covers a range of things that might break
    complex double res = cexp(M_PI * i) + (complex double)1.;
    printf("exp(i * pi) + 1 == %.17g%+.17gi\n", creal(res), cimag(res));
    // Transcendental functions tend to be rather imprecise, so we can only really check that the error isn't too large
    //
    // With gcc 16.2.0, I get 0+1.2246467991473532e-16i, so I'll nudge it up one dp for safety
    assert(cabs(res) < 0.000000000000001);
}
