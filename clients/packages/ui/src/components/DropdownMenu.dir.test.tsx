import React from "react";
import { afterEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "../index";

async function openMenu(dir?: "ltr" | "rtl"): Promise<HTMLElement> {
  render(
    <DropdownMenu dir={dir}>
      <DropdownMenuTrigger>Businesses</DropdownMenuTrigger>
      <DropdownMenuContent>
        <DropdownMenuItem>Northwind</DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>,
  );
  fireEvent.pointerDown(screen.getByRole("button", { name: "Businesses" }), {
    button: 0,
    ctrlKey: false,
  });
  return screen.findByRole("menu");
}

// The menu is drawn in a portal on <body>, and Radix writes its own `dir` on
// it, so it only follows the page when the root is told the page's direction.
describe("the direction of a dropdown menu", () => {
  afterEach(() => {
    document.documentElement.removeAttribute("dir");
  });

  it("is right to left when the document is", async () => {
    document.documentElement.dir = "rtl";
    expect(await openMenu()).toHaveAttribute("dir", "rtl");
  });

  it("is left to right when the document is", async () => {
    document.documentElement.dir = "ltr";
    expect(await openMenu()).toHaveAttribute("dir", "ltr");
  });

  it("is left to right when the document names no direction", async () => {
    expect(await openMenu()).toHaveAttribute("dir", "ltr");
  });

  it("keeps a direction the caller names over the document's", async () => {
    document.documentElement.dir = "rtl";
    expect(await openMenu("ltr")).toHaveAttribute("dir", "ltr");
  });

  it("keeps a right to left the caller names in a left to right document", async () => {
    document.documentElement.dir = "ltr";
    expect(await openMenu("rtl")).toHaveAttribute("dir", "rtl");
  });
});
