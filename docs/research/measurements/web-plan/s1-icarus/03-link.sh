#!/bin/bash
# Static links of ivlpp.wasm, ivl.wasm (with the vvp code generator and the VPI modules) and vvp.wasm
# (with the VPI modules). Run in MSYS2 bash after 02-make.sh.
set -e
R=/c/Research/similera-icarus-wasm
SDK=$R/tools/wasi-sdk-35.0-x86_64-windows
B=${B:-$R/build/iverilog}
OUT=${OUT:-$R/out}
OBJ=$B-obj
mkdir -p $OUT $OBJ
CC="$SDK/bin/clang.exe --target=wasm32-wasip1 --sysroot=$SDK/share/wasi-sysroot"
CXX="$SDK/bin/clang++.exe --target=wasm32-wasip1 --sysroot=$SDK/share/wasi-sysroot"
CFL="-O2 -D_WASI_EMULATED_SIGNAL -D_WASI_EMULATED_PROCESS_CLOCKS -D_WASI_EMULATED_MMAN -D_WASI_EMULATED_GETPID"
LIBS="-lwasi-emulated-signal -lwasi-emulated-process-clocks -lwasi-emulated-mman -lwasi-emulated-getpid"
# 64 MiB initial stack/heap growth is automatic; a bigger stack for the recursive elaborator
LDF="-Wl,-z,stack-size=8388608 -Wl,--initial-memory=33554432 ${EXTRA_LDF}"

# 1. VPI startup tables with module-specific names
cd $B/vpi
for pair in system:sys_table vhdl_sys:vhdl_table vhdl_textio:vhdl_textio v2005_math:v2005_math va_math:va_math v2009:v2009_table; do
  mod=${pair%%:*}; f=${pair##*:}
  $CC $CFL -I. -I.. -DHAVE_CONFIG_H -DICARUS_VPI_CONST=const -Dvlog_startup_routines=ivlwasm_${mod}_startup -c $f.c -o $OBJ/$f.o
done
SYS_O="sys_convert.o sys_countdrivers.o sys_darray.o sys_deposit.o sys_display.o sys_fileio.o sys_finish.o sys_icarus.o sys_plusargs.o sys_queue.o sys_random.o sys_random_mti.o sys_readmem.o sys_readmem_lex.o sys_scanf.o sys_sdf.o sys_time.o sys_vcd.o sys_vcdoff.o vcd_priv.o mt19937int.o sys_priv.o sdf_parse.o sdf_lexor.o stringheap.o vams_simparam.o table_mod.o table_mod_parse.o table_mod_lexor.o vcd_priv2.o"
OTHER_O="sys_clog2.o v2009_array.o v2009_bitvec.o v2009_enum.o v2009_string.o"
VPI_OBJS=""
for o in $SYS_O $OTHER_O; do VPI_OBJS="$VPI_OBJS $B/vpi/$o"; done
for f in sys_table vhdl_table vhdl_textio v2005_math va_math v2009_table; do VPI_OBJS="$VPI_OBJS $OBJ/$f.o"; done

# 2. static dlopen tables
$CC $CFL -DIVLWASM_WITH_VPI -c $B/ivl_static_dl.c -o $OBJ/static_dl_vvp.o
$CC $CFL -DIVLWASM_WITH_VPI -DIVLWASM_WITH_TGT_VVP -c $B/ivl_static_dl.c -o $OBJ/static_dl_ivl.o

# 3. ivlpp
cd $B/ivlpp
$CC $LDF -o $OUT/ivlpp.wasm main.o lexor.o $LIBS
echo "ivlpp.wasm linked"

# 4. vvp
cd $B/vvp
VVP_OBJS="main.o lib_main.o parse.o parse_misc.o lexor.o arith.o array_common.o array.o bufif.o compile.o concat.o dff.o class_type.o enum_type.o extend.o file_line.o latch.o npmos.o part.o permaheap.o reduce.o resolv.o sfunc.o stop.o substitute.o symbols.o ufunc.o codes.o vthread.o schedule.o statistics.o tables.o udp.o vvp_island.o vvp_net.o vvp_net_sig.o vvp_object.o vvp_cobject.o vvp_darray.o event.o logic.o delay.o words.o island_tran.o vpi_modules.o vpi_bit.o vpi_callback.o vpi_cobject.o vpi_const.o vpi_darray.o vpi_event.o vpi_iter.o vpi_mcd.o vpi_priv.o vpi_scope.o vpi_real.o vpi_signal.o vpi_string.o vpi_tasks.o vpi_time.o vpi_vthr_vector.o vpip_bin.o vpip_hex.o vpip_oct.o vpip_to_dec.o vpip_format.o vvp_vpi.o"
$CXX $LDF -o $OUT/vvp.wasm $VVP_OBJS $VPI_OBJS $OBJ/static_dl_vvp.o $LIBS
echo "vvp.wasm linked"

# 5. ivl (+ tgt-vvp + VPI modules; VPI calls that ivl does not implement trap if reached, like RTLD_LAZY)
cd $B
IVL_OBJS="main.o async.o design_dump.o discipline.o dup_expr.o elaborate.o elab_expr.o elaborate_analog.o elab_lval.o elab_net.o elab_scope.o elab_sig.o elab_sig_analog.o elab_type.o emit.o eval_attrib.o eval_tree.o expr_synth.o functor.o lexor.o lexor_keyword.o link_const.o load_module.o netlist.o netmisc.o nettypes.o net_analog.o net_assign.o net_design.o netclass.o netdarray.o netenum.o netparray.o netqueue.o netscalar.o netstruct.o netvector.o net_event.o net_expr.o net_func.o net_func_eval.o net_link.o net_modulo.o net_nex_input.o net_nex_output.o net_proc.o net_scope.o net_tran.o net_udp.o map_named_args.o pad_to_width.o parse.o parse_misc.o pform.o pform_analog.o pform_disciplines.o pform_dump.o pform_package.o pform_pclass.o pform_types.o symbol_search.o sync.o sys_funcs.o verinum.o verireal.o vpi_modules.o target.o Attrib.o HName.o Module.o PClass.o PDelays.o PEvent.o PExpr.o PFunction.o PGate.o PGenerate.o PModport.o PNamedItem.o PPackage.o PScope.o PSpec.o PTimingCheck.o PTask.o PUdp.o PWire.o Statement.o AStatement.o LineInfo.o StringHeap.o cprop.o exposenodes.o nodangle.o synth.o synth2.o syn-rules.o t-dll.o t-dll-api.o t-dll-expr.o t-dll-proc.o t-dll-analog.o"
TGT_OBJS=""
for o in vvp.o draw_class.o draw_delay.o draw_enum.o draw_mux.o draw_net_input.o draw_substitute.o draw_switch.o draw_ufunc.o draw_vpi.o eval_condit.o eval_expr.o eval_object.o eval_real.o eval_string.o eval_vec4.o modpath.o stmt_assign.o vvp_process.o vvp_proc_loops.o vvp_scope.o; do TGT_OBJS="$TGT_OBJS $B/tgt-vvp/$o"; done
$CXX $LDF -Wl,--unresolved-symbols=${IVL_UNRESOLVED:-report-all} -o $OUT/ivl.wasm $IVL_OBJS $TGT_OBJS $VPI_OBJS $OBJ/static_dl_ivl.o $LIBS
echo "ivl.wasm linked"
ls -la $OUT
