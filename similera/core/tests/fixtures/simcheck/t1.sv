module t1;
  logic [7:0] mem [0:3];
  logic a = 0;
  initial begin
    $readmemh("nofile.hex", mem);
    $readmemb("sub/also_missing.mem", mem);
    #5 $error("value was %0d, expected 3", 2);
    assert (a == 1) else $error("assert with message");
    assert (a == 1);
    $warning("just a warning");
    $display("FAIL: something");
    #5 $finish;
  end
endmodule
