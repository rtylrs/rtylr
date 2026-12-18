package domain

import "testing"

func TestMergeProductUpdateChangesSupplyOnlyWhenCarried(t *testing.T) {
	current := Product{Name: "Cups", IsSupply: true}
	cases := []struct {
		name  string
		input ProductInput
		want  bool
	}{
		{name: "full-input caller keeps it", input: ProductInput{Name: "Cups", IsSupply: false}, want: true},
		{name: "partial update without it keeps it", input: ProductInput{Name: "Cups 2", PresentFields: map[string]bool{ProductFieldName: true}}, want: true},
		{name: "carried false clears it", input: ProductInput{IsSupply: false, PresentFields: map[string]bool{ProductFieldIsSupply: true}}, want: false},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := MergeProductUpdate(current, tc.input).IsSupply; got != tc.want {
				t.Fatalf("IsSupply = %v, want %v", got, tc.want)
			}
		})
	}
	marked := MergeProductUpdate(Product{Name: "Milk"}, ProductInput{IsSupply: true, PresentFields: map[string]bool{ProductFieldIsSupply: true}})
	if !marked.IsSupply {
		t.Fatal("carried true did not mark the product a supply")
	}
}
