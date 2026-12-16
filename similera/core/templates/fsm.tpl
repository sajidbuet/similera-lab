# format: 1
# name: Finite-state machine (three processes)
# lang: sv
# description: Moore machine with state register, next-state logic and output logic
# placement: file
# test: elab
# top: fsm3
# param: module | Module name | ident | fsm3
# param: clk | Clock port | ident | clk
# param: rst | Reset port | ident | rst_n
# param: rst_pol | Reset polarity | choice | low | low,high
---
module {{module}} (
  input  logic {{clk}},
  input  logic {{rst}},
  input  logic go,
  output logic busy
);
  typedef enum logic [1:0] {S_IDLE, S_RUN, S_DONE} state_t;
  state_t state, next;

  always_ff @(posedge {{clk}}) begin                          // state register
    if ({{rst_active}}) state <= S_IDLE;
    else                state <= next;
  end

  always_comb begin                                           // next-state logic
    next = state;
    case (state)
      S_IDLE: if (go) next = S_RUN;
      S_RUN:  next = S_DONE;
      S_DONE: next = S_IDLE;
      default: next = S_IDLE;
    endcase
  end

  always_comb busy = (state == S_RUN);                        // output logic
endmodule