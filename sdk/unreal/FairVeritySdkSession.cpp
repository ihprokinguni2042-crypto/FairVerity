#include "FairVeritySdkSession.h"

#include "Dom/JsonValue.h"
#include "HAL/PlatformProcess.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace
{
template <typename Function>
Function Resolve(void* Library, const TCHAR* Symbol)
{
    return reinterpret_cast<Function>(FPlatformProcess::GetDllExport(Library, Symbol));
}
}

TUniquePtr<FFairVeritySdkSession> FFairVeritySdkSession::Open(
    const FString& LibraryPath, FString& OutError)
{
    OutError.Empty();
    if (FPaths::IsRelative(LibraryPath))
    {
        OutError = TEXT("FairVerity needs an absolute library path");
        return nullptr;
    }

    TUniquePtr<FFairVeritySdkSession> Session(new FFairVeritySdkSession());
    Session->Library = FPlatformProcess::GetDllHandle(*LibraryPath);
    if (!Session->Library)
    {
        OutError = TEXT("Could not load the FairVerity library");
        return nullptr;
    }

    const auto Version = Resolve<decltype(&fairverity_abi_version)>(
        Session->Library, TEXT("fairverity_abi_version"));
    const auto Create = Resolve<decltype(&fairverity_validator_new)>(
        Session->Library, TEXT("fairverity_validator_new"));
    Session->FreeValidator = Resolve<decltype(Session->FreeValidator)>(
        Session->Library, TEXT("fairverity_validator_free"));
    Session->ObserveNative = Resolve<decltype(Session->ObserveNative)>(
        Session->Library, TEXT("fairverity_validator_observe"));
    Session->ReadReport = Resolve<decltype(Session->ReadReport)>(
        Session->Library, TEXT("fairverity_report_view"));
    Session->FreeReport = Resolve<decltype(Session->FreeReport)>(
        Session->Library, TEXT("fairverity_report_free"));

    if (!Version || !Create || !Session->FreeValidator || !Session->ObserveNative ||
        !Session->ReadReport || !Session->FreeReport || Version() != FAIRVERITY_ABI_VERSION)
    {
        OutError = TEXT("FairVerity ABI 1 exports are required");
        return nullptr;
    }

    const int32 Status = Create(&Session->Validator);
    if (Status != FAIRVERITY_OK)
    {
        OutError = FString::Printf(TEXT("FairVerity session creation failed (%d)"), Status);
        return nullptr;
    }

    return Session;
}

FFairVeritySdkSession::~FFairVeritySdkSession()
{
    if (Validator)
    {
        FreeValidator(Validator);
    }
    if (Library)
    {
        FPlatformProcess::FreeDllHandle(Library);
    }
}

bool FFairVeritySdkSession::Observe(uint64 ServerTickMs, const FVector& WorldPosition,
                                   FFairVerityMovementReport& OutReport, FString& OutError) const
{
    OutError.Empty();
    FairVerityReport* Report = nullptr;
    const int32 ObserveStatus = ObserveNative(
        Validator, ServerTickMs, WorldPosition.X, WorldPosition.Y, WorldPosition.Z, &Report);
    if (ObserveStatus != FAIRVERITY_OK)
    {
        OutError = FString::Printf(TEXT("FairVerity observation failed (%d)"), ObserveStatus);
        return false;
    }

    FairVerityReportView View{};
    const int32 ViewStatus = ReadReport(Report, &View);
    FString Json;
    if (ViewStatus == FAIRVERITY_OK && View.flags_json)
    {
        Json = UTF8_TO_TCHAR(View.flags_json);
    }
    FreeReport(Report);

    TArray<TSharedPtr<FJsonValue>> Values;
    if (!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Json), Values))
    {
        OutError = TEXT("FairVerity report has an invalid flags array");
        return false;
    }

    TArray<FString> Flags;
    Flags.Reserve(Values.Num());
    for (const auto& Value : Values)
    {
        if (!Value || Value->Type != EJson::String)
        {
            OutError = TEXT("FairVerity report contains a non-string flag");
            return false;
        }
        Flags.Add(Value->AsString());
    }

    OutReport.Risk = View.risk;
    OutReport.Flags = MoveTemp(Flags);
    return true;
}
