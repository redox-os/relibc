#include <err.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

static void write_datemsk(const char *path, const char *contents) {
    FILE *file = fopen(path, "w");
    if (file == NULL)
        err(EXIT_FAILURE, "fopen %s", path);

    if (fputs(contents, file) == EOF)
        err(EXIT_FAILURE, "fputs %s %s", path, contents);

    if (fclose(file) != 0)
        err(EXIT_FAILURE, "fclose %s", path);
}

static void expect_date(const struct tm *tm, int hour, int minute) {
    if (tm == NULL)
        errx(EXIT_FAILURE, "UNEXPECTED: tm == NULL");
    if (tm->tm_year != 126)
        errx(EXIT_FAILURE, "UNEXPECTED: year %d != 126", tm->tm_year);
    if (tm->tm_mon != 11)
        errx(EXIT_FAILURE, "UNEXPECTED: mon %d != 11", tm->tm_mon);
    if (tm->tm_mday != 25)
        errx(EXIT_FAILURE, "UNEXPECTED: mday %d != 25", tm->tm_mday);
    if (tm->tm_hour != hour)
        errx(EXIT_FAILURE, "UNEXPECTED: hour %d != %d", tm->tm_hour, hour);
    if (tm->tm_min != minute)
        errx(EXIT_FAILURE, "UNEXPECTED: min %d != %d", tm->tm_min, minute);
}

int main(void) {
    char datemsk[] = "/tmp/relibc-getdate.XXXXXX";
    int fd = mkstemp(datemsk);
    if (fd == -1)
        err(EXIT_FAILURE, "mkstemp");
    if (close(fd) != 0)
        err(EXIT_FAILURE, "close %s", datemsk);

    if (setenv("DATEMSK", datemsk, 1) != 0)
        err(EXIT_FAILURE, "setenv DATEMSK");

    // The first template does not match; the second one does.
    write_datemsk(datemsk, "%Y/%m/%d\n%Y-%m-%d %H:%M\n");
    const struct tm *result = getdate("2026-12-25 14:30");
    expect_date(result, 14, 30);

    // A template matching only a prefix must not succeed.
    write_datemsk(datemsk, "%Y-%m-%d\n%Y-%m-%d %H:%M\n");
    result = getdate("2026-12-25 14:30");
    expect_date(result, 14, 30);

    // No template matches.
    write_datemsk(datemsk, "%Y/%m/%d\n");
    if (getdate("not a date") != NULL)
        errx(EXIT_FAILURE, "UNEXPECTED: invalid date matched");
    if (getdate_err != 4)
        errx(EXIT_FAILURE, "UNEXPECTED: getdate_err %d != 4", getdate_err);

    // DATEMSK must be defined.
    if (unsetenv("DATEMSK") != 0)
        err(EXIT_FAILURE, "unsetenv DATEMSK");
    if (getdate("2026-12-25") != NULL)
        errx(EXIT_FAILURE, "UNEXPECTED: getdate succeeded without DATEMSK");
    if (getdate_err != 1)
        errx(EXIT_FAILURE, "UNEXPECTED: getdate_err %d != 1", getdate_err);

    // getdate() reuses its static result storage.
    if (setenv("DATEMSK", datemsk, 1) != 0)
        err(EXIT_FAILURE, "setenv DATEMSK");
    write_datemsk(datemsk, "%Y-%m-%d %H:%M\n");
    const struct tm *first = getdate("2026-12-25 14:30");
    const struct tm *second = getdate("2026-12-25 15:45");
    if (first != second)
        errx(EXIT_FAILURE, "UNEXPECTED: getdate storage changed");
    expect_date(second, 15, 45);

    if (unlink(datemsk) != 0)
        err(EXIT_FAILURE, "unlink %s", datemsk);

    return EXIT_SUCCESS;
}
