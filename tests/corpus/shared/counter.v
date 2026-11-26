module counter(input clk, input rst, output reg [7:0] q);
  // A free-running counter.
// tag::body[]
always @(posedge clk) begin
  if (rst) q <= 8'd0;     // <1>
  else     q <= q + 8'd1; // <2>
end
// end::body[]
endmodule
