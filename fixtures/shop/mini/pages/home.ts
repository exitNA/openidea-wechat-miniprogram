Page({
  data: { user: { name: "购物车" } },
  submit() {
    wx.navigateTo({ url: "/pages/cart?from=home" })
  }
})
