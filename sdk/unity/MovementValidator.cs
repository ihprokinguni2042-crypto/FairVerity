using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
using UnityEngine;

namespace FairVerity
{
    public readonly struct MovementReport
    {
        internal MovementReport(double risk, string[] flags)
        {
            Risk = risk;
            Flags = flags;
        }

        public double Risk { get; }
        public string[] Flags { get; }
    }

    public sealed class MovementValidator : IDisposable
    {
        private readonly ValidatorHandle validator = new ValidatorHandle();

        public MovementValidator()
        {
            uint version = Native.fairverity_abi_version();
            if (version != 1)
                throw new InvalidOperationException($"FairVerity ABI 1 required, found {version}");

            Check(Native.fairverity_validator_new(out IntPtr handle));
            validator.Initialize(handle);
        }

        public MovementReport Observe(ulong serverTickMs, Vector3 position)
        {
            using (var report = new ReportHandle())
            {
                Check(Native.fairverity_validator_observe(
                    validator, serverTickMs, position.x, position.y, position.z, out IntPtr handle));
                report.Initialize(handle);

                Check(Native.fairverity_report_view(report, out Native.ReportView view));
                string json = Marshal.PtrToStringUTF8(view.FlagsJson);
                if (json == null)
                    throw new InvalidOperationException("FairVerity report has no flags array");

                var envelope = JsonUtility.FromJson<FlagEnvelope>("{\"flags\":" + json + "}");
                return new MovementReport(view.Risk, envelope.flags);
            }
        }

        public void Dispose() => validator.Dispose();

        private static void Check(int status)
        {
            if (status != 0)
                throw new InvalidOperationException($"FairVerity returned status {status}");
        }

        [Serializable]
        private sealed class FlagEnvelope
        {
            public string[] flags = Array.Empty<string>();
        }

        private sealed class ValidatorHandle : SafeHandleZeroOrMinusOneIsInvalid
        {
            internal ValidatorHandle() : base(true) { }
            internal void Initialize(IntPtr value) => SetHandle(value);

            protected override bool ReleaseHandle()
            {
                Native.fairverity_validator_free(handle);
                return true;
            }
        }

        private sealed class ReportHandle : SafeHandleZeroOrMinusOneIsInvalid
        {
            internal ReportHandle() : base(true) { }
            internal void Initialize(IntPtr value) => SetHandle(value);

            protected override bool ReleaseHandle()
            {
                Native.fairverity_report_free(handle);
                return true;
            }
        }

        private static class Native
        {
            private const string Library = "fairverity";

            [StructLayout(LayoutKind.Sequential)]
            internal struct ReportView
            {
                internal double Risk;
                internal IntPtr FlagsJson;
            }

            [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
            internal static extern uint fairverity_abi_version();

            [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
            internal static extern int fairverity_validator_new(out IntPtr validator);

            [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
            internal static extern void fairverity_validator_free(IntPtr validator);

            [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
            internal static extern int fairverity_validator_observe(
                ValidatorHandle validator, ulong tickMs, double x, double y, double z,
                out IntPtr report);

            [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
            internal static extern int fairverity_report_view(ReportHandle report, out ReportView view);

            [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
            internal static extern void fairverity_report_free(IntPtr report);
        }
    }
}
