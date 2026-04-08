import express from 'express';
import { Pool } from 'pg';
import jwt from 'jsonwebtoken';

const SECRET = process.env.JWT_SECRET;
const pool = new Pool({ connectionString: process.env.DATABASE_URL });

// Pure utility
function sanitizeEmail(email) {
  return email.trim().toLowerCase();
}

// Pure computation
function calculateDiscount(price, tier) {
  if (tier === 'gold') {
    return price * 0.2;
  } else if (tier === 'silver') {
    return price * 0.1;
  }
  return 0;
}

// Impure: reads global, calls unknown, throws
export async function authenticate(req, res, next) {
  const token = req.headers.authorization;
  if (!token) {
    throw new Error('Unauthorized');
  }
  const decoded = jwt.verify(token, SECRET);
  req.user = decoded;
  next();
}

// Impure: database access, property writes
export async function getUser(req, res) {
  const { rows } = await pool.query('SELECT * FROM users WHERE id = $1', [req.params.id]);
  if (rows.length === 0) {
    return res.status(404).json({ error: 'Not found' });
  }
  res.json(rows[0]);
}

// Impure: database write
export async function createUser(req, res) {
  const email = sanitizeEmail(req.body.email);
  const { rows } = await pool.query(
    'INSERT INTO users (email, name) VALUES ($1, $2) RETURNING *',
    [email, req.body.name]
  );
  res.status(201).json(rows[0]);
}

// Dead code example
function legacyHandler(req, res) {
  return res.status(200).json({ ok: true });
  console.log('This never executes');
  const unused = 42;
}

// Complex function
export function processOrder(order, user) {
  const discount = calculateDiscount(order.total, user.tier);
  const tax = order.total * 0.21;
  const shipping = order.weight > 5 ? 9.99 : order.weight > 2 ? 4.99 : 0;

  if (order.items.length === 0) {
    throw new Error('Empty order');
  }

  const total = order.total - discount + tax + shipping;
  return {
    subtotal: order.total,
    discount,
    tax,
    shipping,
    total,
    tier: user.tier || 'standard',
  };
}

export default express.Router();
