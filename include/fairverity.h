#ifndef FAIRVERITY_H
#define FAIRVERITY_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define FAIRVERITY_ABI_VERSION 1u

enum FairVerityStatus {
    FAIRVERITY_OK = 0,
    FAIRVERITY_INVALID_ARGUMENT = 1,
    FAIRVERITY_INTERNAL_ERROR = 2,
};

typedef struct FairVerityValidator FairVerityValidator;
typedef struct FairVerityReport FairVerityReport;

typedef struct FairVerityReportView {
    double risk;
    /* Borrowed, null-terminated UTF-8 JSON array. Valid until the report is freed. */
    const char *flags_json;
} FairVerityReportView;

uint32_t fairverity_abi_version(void);

/* Allocate one validator per authoritative player session. */
int32_t fairverity_validator_new(FairVerityValidator **out_validator);

/* The caller must finish all operations on the handle before freeing it. NULL is safe. */
void fairverity_validator_free(FairVerityValidator *validator);

/* Submit samples in server-tick order. A successful call gives the caller a report. */
int32_t fairverity_validator_observe(const FairVerityValidator *validator,
                                     uint64_t tick_ms, double x, double y, double z,
                                     FairVerityReport **out_report);

int32_t fairverity_report_view(const FairVerityReport *report, FairVerityReportView *out_view);

/* The caller must finish using the report and any views before freeing it. NULL is safe. */
void fairverity_report_free(FairVerityReport *report);

#ifdef __cplusplus
}
#endif

#endif
