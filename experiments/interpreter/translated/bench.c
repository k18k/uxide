// Times the package of `guest` after `wasm2c` has translated it. The functions under the
// includes stand in for the base; there is no file and no clock that moves.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "guest.h"
struct w2c_host{int x;}; struct w2c_wasi__snapshot__preview1{int x;};
static w2c_guest G; static double SUM;
static u8* mem(void){ return w2c_guest_memory(&G)->data; }
void w2c_host_apply(struct w2c_host* self, u32 a1, u32 a2) { const u8*p=mem()+a1; for(u32 i=0;i<a2/16;i++){ u32 x,y; double v; memcpy(&x,p+16*i,4); memcpy(&y,p+16*i+4,4); memcpy(&v,p+16*i+8,8); SUM+=v+(double)(x^y);} }
void w2c_host_set_number(struct w2c_host* self, u32 a1, u32 a2, f64 a3) { SUM += a3 + (double)(a1 ^ a2); }
void w2c_host_set_text(struct w2c_host* self, u32 a1, u32 a2, u32 a3) { (void)a2; SUM += a3 + (double)a1; }
u32 w2c_wasi__snapshot__preview1_clock_time_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u64 a2, u32 a3) { (void)a1;(void)a2; u64 t=1767000000000000000ull; memcpy(mem()+a3,&t,8); return 0; }
u32 w2c_wasi__snapshot__preview1_environ_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2) { return 0; }
u32 w2c_wasi__snapshot__preview1_environ_sizes_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2) { memset(mem()+a1,0,4); memset(mem()+a2,0,4); return 0; }
u32 w2c_wasi__snapshot__preview1_fd_close(struct w2c_wasi__snapshot__preview1* self, u32 a1) { return 8; }
u32 w2c_wasi__snapshot__preview1_fd_fdstat_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2) { return 8; }
u32 w2c_wasi__snapshot__preview1_fd_filestat_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2) { return 8; }
u32 w2c_wasi__snapshot__preview1_fd_prestat_dir_name(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3) { return 8; }
u32 w2c_wasi__snapshot__preview1_fd_prestat_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2) { return 8; }
u32 w2c_wasi__snapshot__preview1_fd_read(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3, u32 a4) { return 8; }
u32 w2c_wasi__snapshot__preview1_fd_readdir(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3, u64 a4, u32 a5) { return 8; }
u32 w2c_wasi__snapshot__preview1_fd_write(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3, u32 a4) { (void)a1; u32 sum=0; for (u32 i=0;i<a3;i++){ u32 l; memcpy(&l, mem()+a2+8*i+4, 4); sum+=l; } memcpy(mem()+a4,&sum,4); return 0; }
u32 w2c_wasi__snapshot__preview1_path_filestat_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3, u32 a4, u32 a5) { return 8; }
u32 w2c_wasi__snapshot__preview1_path_open(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3, u32 a4, u32 a5, u64 a6, u64 a7, u32 a8, u32 a9) { return 8; }
u32 w2c_wasi__snapshot__preview1_path_remove_directory(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3) { return 8; }
u32 w2c_wasi__snapshot__preview1_path_unlink_file(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2, u32 a3) { return 8; }
void w2c_wasi__snapshot__preview1_proc_exit(struct w2c_wasi__snapshot__preview1* self, u32 a1) { exit(3); }
u32 w2c_wasi__snapshot__preview1_random_get(struct w2c_wasi__snapshot__preview1* self, u32 a1, u32 a2) { memset(mem()+a1, 7, a2); return 0; }
static double now(void){ struct timespec t; clock_gettime(CLOCK_MONOTONIC,&t); return t.tv_sec*1e3+t.tv_nsec/1e6; }
static int cmp(const void*a,const void*b){ double x=*(double*)a,y=*(double*)b; return (x>y)-(x<y); }
#define BENCH(name, call) { double t[60]; u32 r=0; for(int i=0;i<60;i++){ double s=now(); r=call; t[i]=now()-s; } qsort(t,60,sizeof(double),cmp); printf("%-8s %.3f ms  (%u)\n", name, t[30], r); }
int main(void){ struct w2c_host h; struct w2c_wasi__snapshot__preview1 w; double s=now(); wasm_rt_init(); wasm2c_guest_instantiate(&G,&h,&w); w2c_guest_0x5Finitialize(&G); printf("start    %.3f ms\n", now()-s); w2c_guest_prepare(&G);
BENCH("json", w2c_guest_decode_json(&G)) BENCH("sort", w2c_guest_sort_filter(&G)) BENCH("effects", w2c_guest_effects(&G,1000)) BENCH("screen", w2c_guest_build_screen(&G)) printf("%f\n",SUM); return 0; }
