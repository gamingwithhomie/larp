/* What NtDelayExecution returns, for linux/tests/wine-delay-execution.sh (ntdll-cheaper-yield.patch).
 * Run pinned to one CPU (taskset -c N): "alone" then means no other thread of ours can run, "peer" that a spinning
 * thread of ours is runnable on that CPU. Prints one line per case: <case> <status>=<count>... (statuses in hex).
 * Build: x86_64-w64-mingw32-gcc -O1 -o delay-execution.exe delay-execution.c */
#include <windows.h>
#include <stdio.h>

typedef LONG (WINAPI *delay_fn)(BOOLEAN, const LARGE_INTEGER *);
static delay_fn delay;
static volatile LONG spin = 1;
static volatile LONG apcs;

static DWORD WINAPI spinner(void *arg) { (void)arg; while (spin) {} return 0; }
static void CALLBACK count_apc(ULONG_PTR arg) { (void)arg; InterlockedIncrement(&apcs); }

/* Calls delay(alertable, timeout) n times, an APC queued before each call when queue_apc, and prints the statuses. */
static void run(const char *name, BOOLEAN alertable, LONGLONG timeout, int n, int queue_apc)
{
    LONG status[8]; int count[8], kinds = 0, i, k;
    LARGE_INTEGER t;
    t.QuadPart = timeout;
    apcs = 0;
    for (i = 0; i < n; i++)
    {
        LONG s;
        if (queue_apc) QueueUserAPC(count_apc, GetCurrentThread(), 0);
        s = delay(alertable, &t);
        for (k = 0; k < kinds && status[k] != s; k++) {}
        if (k == kinds && kinds < 8) { status[kinds] = s; count[kinds++] = 0; }
        if (k < kinds) count[k]++;
    }
    printf("%s", name);
    for (k = 0; k < kinds; k++) printf(" %lx=%d", (unsigned long)status[k], count[k]);
    if (queue_apc)
    {
        LONG ran = apcs;
        SleepEx(0, TRUE);  /* drains the APCs a non-alertable call left queued */
        printf(" apcs_run=%ld", ran);
    }
    printf("\n");
    fflush(stdout);
}

int main(void)
{
    HANDLE peer;
    delay = (delay_fn)GetProcAddress(GetModuleHandleA("ntdll.dll"), "NtDelayExecution");
    if (!delay) { printf("error: no NtDelayExecution\n"); return 1; }

    run("zero_nonalertable_alone", FALSE, 0, 2000, 0);
    run("zero_alertable_alone", TRUE, 0, 200, 0);
    run("zero_alertable_apc", TRUE, 0, 200, 1);
    run("zero_nonalertable_apc", FALSE, 0, 200, 1);
    run("timeout_nonalertable", FALSE, -10000, 20, 0);     /* 1 ms, relative */
    run("timeout_alertable", TRUE, -10000, 20, 0);
    run("timeout_alertable_apc", TRUE, -10000, 20, 1);

    peer = CreateThread(NULL, 0, spinner, NULL, 0, NULL);
    Sleep(50);  /* let the spinner start */
    run("zero_nonalertable_peer", FALSE, 0, 2000, 0);
    run("zero_alertable_peer", TRUE, 0, 200, 0);
    spin = 0;
    WaitForSingleObject(peer, INFINITE);
    CloseHandle(peer);
    return 0;
}
