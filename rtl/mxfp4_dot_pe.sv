// Synthesizable 32-lane MXFP4 (E2M1) integer dot-product PE with synchronous active-low reset.
// Matches bit-for-bit the exact x4 integer accumulator in `src/lib.rs:rtl_model_mxfp4_dot32`.
module mxfp4_dot_pe #(
    parameter int LANES = 32,
    parameter int ACC_WIDTH = 14 // Required to hold [-4608, +4608] without wraparound!
) (
    input  logic                          clk,
    input  logic                          rst_n,
    input  logic                          valid_i,
    input  logic [LANES-1:0][3:0]         a_e2m1_i,
    input  logic [LANES-1:0][3:0]         b_e2m1_i,
    input  logic [7:0]                    scale_a_e8m0_i,
    input  logic [7:0]                    scale_b_e8m0_i,
    output logic                          valid_o,
    output logic signed [ACC_WIDTH-1:0]   acc_x4_o,
    output logic                          nan_o,
    output logic signed [9:0]             net_exp_o
);
    function automatic logic signed [4:0] decode_e2m1_x2(input logic [3:0] code);
        logic [4:0] mag;
        unique case (code[2:0])
            3'd0: mag = 5'd0;
            3'd1: mag = 5'd1;
            3'd2: mag = 5'd2;
            3'd3: mag = 5'd3;
            3'd4: mag = 5'd4;
            3'd5: mag = 5'd6;
            3'd6: mag = 5'd8;
            3'd7: mag = 5'd12;
        endcase
        return code[3] ? -$signed(mag) : $signed(mag);
    endfunction

    logic signed [ACC_WIDTH-1:0] sum_comb;
    always_comb begin
        sum_comb = '0;
        for (int i = 0; i < LANES; i++) begin
            sum_comb += ACC_WIDTH'(decode_e2m1_x2(a_e2m1_i[i]) * decode_e2m1_x2(b_e2m1_i[i]));
        end
    end

    always_ff @(posedge clk) begin
        if (!rst_n) begin
            valid_o   <= 1'b0;
            acc_x4_o  <= '0;
            nan_o     <= 1'b0;
            net_exp_o <= '0;
        end else begin
            valid_o   <= valid_i;
            nan_o     <= (scale_a_e8m0_i == 8'hFF) || (scale_b_e8m0_i == 8'hFF);
            acc_x4_o  <= (scale_a_e8m0_i == 8'hFF || scale_b_e8m0_i == 8'hFF) ? '0 : sum_comb;
            net_exp_o <= $signed({2'b0, scale_a_e8m0_i}) + $signed({2'b0, scale_b_e8m0_i}) - 10'sd256;
        end
    end
endmodule
