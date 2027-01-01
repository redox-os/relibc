double strtod(const char *nptr, char **endptr);

double wcstod(const int *nptr, int **endptr);

long double strtold(const char *nptr, char **endptr) {
    return (long double)strtod(nptr, endptr);
}

long double wcstold(const int *nptr, int **endptr) {
    return (long double)wcstod(nptr, endptr);
}

double relibc_ldtod(const long double* val) {
    return (double)(*val);
}

void relibc_dtold(double val, long double* out) {
    *out = (long double)val;
}
