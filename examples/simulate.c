#include "fairverity.h"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void)
{
    const struct Sample {
        uint64_t tick_ms;
        double x;
    } samples[] = {{0, 0.0}, {100, 0.4}, {200, 10.4}, {300, 20.4}, {400, 30.4}};

    if (fairverity_abi_version() != FAIRVERITY_ABI_VERSION) {
        fputs("FairVerity ABI version mismatch\n", stderr);
        return EXIT_FAILURE;
    }

    FairVerityValidator *validator = NULL;
    if (fairverity_validator_new(&validator) != FAIRVERITY_OK) {
        fputs("FairVerity could not create a session\n", stderr);
        return EXIT_FAILURE;
    }

    int result = EXIT_SUCCESS;
    const size_t count = sizeof(samples) / sizeof(samples[0]);
    for (size_t index = 0; index < count; ++index) {
        FairVerityReport *report = NULL;
        FairVerityReportView view;
        const struct Sample sample = samples[index];
        if (fairverity_validator_observe(validator, sample.tick_ms, sample.x, 0.0, 0.0,
                                         &report) != FAIRVERITY_OK ||
            fairverity_report_view(report, &view) != FAIRVERITY_OK) {
            fputs("FairVerity could not read a report\n", stderr);
            fairverity_report_free(report);
            result = EXIT_FAILURE;
            break;
        }

        printf("{\"tick_ms\":%" PRIu64 ",\"risk\":%.2f,\"flags\":%s}\n",
               sample.tick_ms, view.risk, view.flags_json);
        if (index == count - 1) {
            if (view.risk <= 0.0 || strstr(view.flags_json, "\"speed_limit_exceeded\"") == NULL) {
                fputs("Expected a confirmed movement signal\n", stderr);
                result = EXIT_FAILURE;
            }
        } else if (view.risk != 0.0) {
            fputs("Expected zero risk before confirmation\n", stderr);
            result = EXIT_FAILURE;
        }

        fairverity_report_free(report);
    }

    fairverity_validator_free(validator);
    return result;
}
