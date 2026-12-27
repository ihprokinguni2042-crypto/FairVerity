#pragma once

#include "CoreMinimal.h"
#include "fairverity.h"

struct FFairVerityMovementReport
{
    double Risk = 0.0;
    TArray<FString> Flags;
};

class FFairVeritySdkSession final
{
public:
    static TUniquePtr<FFairVeritySdkSession> Open(const FString& LibraryPath, FString& OutError);
    ~FFairVeritySdkSession();

    FFairVeritySdkSession(const FFairVeritySdkSession&) = delete;
    FFairVeritySdkSession& operator=(const FFairVeritySdkSession&) = delete;

    bool Observe(uint64 ServerTickMs, const FVector& WorldPosition,
                 FFairVerityMovementReport& OutReport, FString& OutError) const;

private:
    FFairVeritySdkSession() = default;

    void* Library = nullptr;
    FairVerityValidator* Validator = nullptr;
    decltype(&fairverity_validator_free) FreeValidator = nullptr;
    decltype(&fairverity_validator_observe) ObserveNative = nullptr;
    decltype(&fairverity_report_view) ReadReport = nullptr;
    decltype(&fairverity_report_free) FreeReport = nullptr;
};
