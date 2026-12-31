// Example testbench (documentation only — not executed by cargo test).
// External simulators are optional and not required for BabelRTL core tests.

`timescale 1ns/1ps

module counter_tb;
    reg clk = 0;
    reg rst = 1;
    wire [7:0] count;

    counter dut (
        .clk(clk),
        .rst(rst),
        .count(count)
    );

    always #5 clk = ~clk;

    initial begin
        #20 rst = 0;
        #200;
        $display("count = %0d", count);
        $finish;
    end
endmodule
