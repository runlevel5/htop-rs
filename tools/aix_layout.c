/*
 * Print the sizes and field offsets of the AIX structures that
 * src/platform/aix.rs declares by hand, so its compile-time assertions can be
 * checked against the system headers of a given AIX release.
 *
 * On AIX:
 *   gcc -maix64 -o aix_layout tools/aix_layout.c && ./aix_layout
 * (or: ibm-clang -m64 ...)
 */
#include <stddef.h>
#include <stdio.h>

#include <libperfstat.h>
#include <procinfo.h>

#define SIZE(t) printf("%-28s size %5zu\n", #t, sizeof(t))
#define FIELD(t, f) printf("  %-26s offset %5zu size %4zu\n", #f, offsetof(t, f), sizeof(((t *)0)->f))

int main(void)
{
    SIZE(struct procentry64);
    FIELD(struct procentry64, pi_uid);
    FIELD(struct procentry64, pi_ttyp);
    FIELD(struct procentry64, pi_ttyd);
    FIELD(struct procentry64, pi_nice);
    FIELD(struct procentry64, pi_state);
    FIELD(struct procentry64, pi_flags);
    FIELD(struct procentry64, pi_thcount);
    FIELD(struct procentry64, pi_pri);
    FIELD(struct procentry64, pi_comm);
    FIELD(struct procentry64, pi_majflt);
    FIELD(struct procentry64, pi_minflt);
    FIELD(struct procentry64, pi_size);
    FIELD(struct procentry64, pi_cred);
    FIELD(struct procentry64, pi_ru);
    FIELD(struct procentry64, pi_cru);
    FIELD(struct procentry64, pi_start);
    FIELD(struct procentry64, pi_rlimit);
    FIELD(struct procentry64, pi_drss);
    FIELD(struct procentry64, pi_trss);
    FIELD(struct procentry64, pi_sdsize);
    FIELD(struct procentry64, pi_signal);
    FIELD(struct procentry64, pi_policy);
    FIELD(struct procentry64, pi_ppri);
    SIZE(struct trusage64);
    FIELD(struct trusage64, ru_utime);
    FIELD(struct trusage64, ru_stime);

    SIZE(struct thrdentry64);
    FIELD(struct thrdentry64, ti_pid);
    FIELD(struct thrdentry64, ti_state);
    FIELD(struct thrdentry64, ti_cpuid);
    FIELD(struct thrdentry64, ti_affinity);

    SIZE(perfstat_id_t);
    SIZE(perfstat_cpu_total_t);
    FIELD(perfstat_cpu_total_t, ncpus_cfg);
    FIELD(perfstat_cpu_total_t, user);
    FIELD(perfstat_cpu_total_t, wait);
    FIELD(perfstat_cpu_total_t, lbolt);
    FIELD(perfstat_cpu_total_t, loadavg);
    SIZE(perfstat_cpu_t);
    FIELD(perfstat_cpu_t, user);
    FIELD(perfstat_cpu_t, wait);
    SIZE(perfstat_memory_total_t);
    FIELD(perfstat_memory_total_t, real_total);
    FIELD(perfstat_memory_total_t, real_free);
    FIELD(perfstat_memory_total_t, numperm);
    FIELD(perfstat_memory_total_t, pgsp_total);
    FIELD(perfstat_memory_total_t, pgsp_free);
    FIELD(perfstat_memory_total_t, real_avail);
    SIZE(perfstat_disk_total_t);
    FIELD(perfstat_disk_total_t, wblks);
    FIELD(perfstat_disk_total_t, rblks);
    FIELD(perfstat_disk_total_t, time);
    SIZE(perfstat_netinterface_t);
    FIELD(perfstat_netinterface_t, ipackets);
    FIELD(perfstat_netinterface_t, ibytes);
    FIELD(perfstat_netinterface_t, opackets);
    FIELD(perfstat_netinterface_t, obytes);
    return 0;
}
