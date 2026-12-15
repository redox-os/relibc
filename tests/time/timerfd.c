#include <errno.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/timerfd.h>
#include <time.h>
#include <unistd.h>

#include "test_helpers.h"

int main(void) {
    long COUNTDOWN_MILLISECONDS = 100;
    int status = 0;
    struct itimerspec current_timer_spec = {0};
    struct itimerspec new_timer_spec = {0};
    new_timer_spec.it_value.tv_sec = 0;
    new_timer_spec.it_value.tv_nsec = COUNTDOWN_MILLISECONDS * 1000000;

    // use an invalid timerfd
    status = timerfd_gettime(-1, &current_timer_spec);
    ERROR_IF(timerfd_gettime, status, == 0);
    UNEXP_IF(timerfd_gettime, errno, != EBADF);
    status = timerfd_settime(-1, 0, &new_timer_spec, NULL);
    ERROR_IF(timerfd_settime, status, == 0);
    UNEXP_IF(timerfd_settime, errno, != EBADF);
    printf("invalid_timerfd: ok\n");

    // create a timerfd
    int tfd = timerfd_create(CLOCK_MONOTONIC, 0);
    ERROR_IF(timerfd_create, tfd, == -1);

    printf("timerfd_create: ok\n");

    // check that no timer has been configured yet
    status = timerfd_gettime(tfd, &current_timer_spec);
    ERROR_IF(timerfd_gettime, status, == -1);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_value.tv_sec, != 0);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_value.tv_nsec, != 0);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_interval.tv_sec, != 0);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_interval.tv_nsec, != 0);
    printf("timerfd_gettime: ok\n");

    // start a one-shot timer
    status = timerfd_settime(tfd, 0, &new_timer_spec, &current_timer_spec);
    ERROR_IF(timerfd_settime, status, == -1);
    // check that there has been no previous timer
    UNEXP_IF(timerfd_settime, current_timer_spec.it_value.tv_sec, != 0);
    UNEXP_IF(timerfd_settime, current_timer_spec.it_value.tv_nsec, != 0);

    // timerfd_gettime reports the active timer
    status = timerfd_gettime(tfd, &current_timer_spec);
    ERROR_IF(timerfd_gettime, status, == -1);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_value.tv_sec, != 0);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_value.tv_nsec, == 0);

    // block in read until expiration
    uint64_t expirations = 0;
    ssize_t bytes_read = read(tfd, &expirations, sizeof(expirations));
    ERROR_IF(read, bytes_read, == -1);
    UNEXP_IF(read, bytes_read, != sizeof(expirations));
    UNEXP_IF(read, expirations, != 1);

    // one-shot timer is now disarmed
    status = timerfd_gettime(tfd, &current_timer_spec);
    ERROR_IF(timerfd_gettime, status, == -1);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_value.tv_sec, != 0);
    UNEXP_IF(timerfd_gettime, current_timer_spec.it_value.tv_nsec, != 0);
    printf("timerfd_settime: ok\n");

    // poll + TFD_TIMER_ABSTIME
    struct itimerspec periodic_spec = {0};
    status = clock_gettime(CLOCK_MONOTONIC, &periodic_spec.it_value);
    ERROR_IF(clock_gettime, status, == -1);
    periodic_spec.it_value.tv_nsec += 50 * 1000000;
    if (periodic_spec.it_value.tv_nsec >= 1000000000) {
        periodic_spec.it_value.tv_sec += 1;
        periodic_spec.it_value.tv_nsec -= 1000000000;
    }
    periodic_spec.it_interval.tv_nsec = 50 * 1000000;

    status = timerfd_settime(tfd, TFD_TIMER_ABSTIME, &periodic_spec, NULL);
    ERROR_IF(timerfd_settime, status, == -1);

    struct pollfd pfd = {
        .fd = tfd,
        .events = POLLIN,
        .revents = 0,
    };
    status = poll(&pfd, 1, 500);
    ERROR_IF(poll, status, == -1);
    UNEXP_IF(poll, status, != 1);
    UNEXP_IF(poll, (pfd.revents & POLLIN), == 0);

    expirations = 0;
    bytes_read = read(tfd, &expirations, sizeof(expirations));
    ERROR_IF(read, bytes_read, == -1);
    UNEXP_IF(read, bytes_read, != sizeof(expirations));
    UNEXP_IF(read, expirations, == 0);

    // disarm the timer
    struct itimerspec disarm_spec = {0};
    status = timerfd_settime(tfd, 0, &disarm_spec, &current_timer_spec);
    ERROR_IF(timerfd_settime, status, == -1);
    UNEXP_IF(timerfd_settime, current_timer_spec.it_interval.tv_nsec, != 50 * 1000000);
    printf("timerfd_poll: ok\n");

    // close the timerfd
    status = close(tfd);
    ERROR_IF(close, status, == -1);

    // any attempts to use the closed fd should report EBADF
    status = timerfd_gettime(tfd, &current_timer_spec);
    ERROR_IF(timerfd_gettime, status, == 0);
    UNEXP_IF(timerfd_gettime, errno, != EBADF);
    status = timerfd_settime(tfd, 0, &new_timer_spec, &current_timer_spec);
    ERROR_IF(timerfd_settime, status, == 0);
    UNEXP_IF(timerfd_settime, errno, != EBADF);
    printf("timerfd_close: ok\n");

    // non-blocking read when disarmed should fail with EAGAIN
    int nb_tfd = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK | TFD_CLOEXEC);
    ERROR_IF(timerfd_create, nb_tfd, == -1);
    bytes_read = read(nb_tfd, &expirations, sizeof(expirations));
    ERROR_IF(read, bytes_read, != -1);
    UNEXP_IF(read, errno, != EAGAIN);
    status = close(nb_tfd);
    ERROR_IF(close, status, == -1);
    printf("timerfd_nonblock: ok\n");

    return EXIT_SUCCESS;
}
