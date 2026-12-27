using UnityEngine;

namespace FairVerity
{
    public sealed class MovementSample : MonoBehaviour
    {
        private void Start()
        {
            using (var validator = new MovementValidator())
            {
                float[] positions = { 0f, 0.4f, 10.4f, 20.4f, 30.4f };
                for (int index = 0; index < positions.Length; index++)
                {
                    ulong tickMs = (ulong)index * 100;
                    var report = validator.Observe(tickMs, new Vector3(positions[index], 0, 0));
                    Debug.Log($"FairVerity {tickMs} ms | risk {report.Risk} | {string.Join(", ", report.Flags)}");
                }
            }
        }
    }
}
