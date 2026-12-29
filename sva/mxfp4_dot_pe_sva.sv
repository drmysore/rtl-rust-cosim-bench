// Formal SystemVerilog Assertions (SVA) for mxfp4_dot_pe.
// Intended for SymbiYosys / JasperGold / VC Formal bind verification.
module mxfp4_dot_pe_sva #(
    parameter int ACC_WIDTH = 14
) (
    input logic                        clk,
    input logic                        rst_n,
    input logic                        valid_i,
    input logic [7:0]                  scale_a_e8m0_i,
    input logic [7:0]                  scale_b_e8m0_i,
    input logic                        valid_o,
    input logic signed [ACC_WIDTH-1:0] acc_x4_o,
    input logic                        nan_o
);
    // 1. Synchronous active-low reset clears valid and accumulator
    a_reset_clears: assert property (
        @(posedge clk) !rst_n |=> (!valid_o && acc_x4_o == '0 && !nan_o)
    );

    // 2. Exact mathematical bound: 32 lanes * (+/-12 * +/-12) = [-4608, +4608]
    a_acc_range_bound: assert property (
        @(posedge clk) disable iff (!rst_n)
        valid_o |-> (acc_x4_o >= -14'sd4608 && acc_x4_o <= 14'sd4608)
    );

    // 3. E8M0 NaN sentinel propagation
    a_nan_propagation: assert property (
        @(posedge clk) disable iff (!rst_n)
        (valid_i && (scale_a_e8m0_i == 8'hFF || scale_b_e8m0_i == 8'hFF)) |=> (nan_o && acc_x4_o == '0)
    );
endmodule
